//! Tencent's quote for shares, indices and funds: `minute/query?code=sh600519` answers JSON (its
//! names unicode-escaped, so the body stays ASCII) whose `data.<code>.qt.<code>` array is the same
//! field list `qt.gtimg.cn` serves: [3] last price, [4] previous close, [30] the Beijing quote
//! time. (`qt.gtimg.cn` itself is GBK and unreadable here.) Mainland futures: Sina's quote list
//! is GBK too, so a contract's price is the newest daily close against the one before it, from
//! Sina's daily JSON.

use super::klines::futures_days;
use super::wire::beijing_ms;
use super::Tencent;
use crate::error::{ErrorKind, ProviderError};
use crate::ports::http::Http;
use crate::venue::quotes::{Fetched, Outcome, QuoteRequest, QuoteSource};
use degenview_market_core::DataSource;
use degenview_market_core::exchange::Market;
use degenview_market_core::market::grammar::tencent::is_stock_code;
use degenview_market_core::market::quote::SourceQuote;
use serde_json::Value;

const QUOTE_URL: &str = "https://web.ifzq.gtimg.cn/appstock/app/minute/query?code=";

impl QuoteSource for Tencent {
    fn batch_size(&self, _: Market) -> usize {
        1
    }

    fn fetch_quotes(&self, _: Market, requests: &[QuoteRequest]) -> Result<Fetched, ProviderError> {
        let mut outcome = Outcome::default();
        for request in requests {
            let symbol = request.symbol.as_str().to_owned();
            let answer = if is_stock_code(&symbol) {
                share_quote(self.http.as_ref(), &symbol)
            } else {
                futures_quote(self.http.as_ref(), &symbol)
            };
            match answer {
                Ok(Some(quote)) => {
                    outcome.quotes.insert(symbol, quote);
                }
                Ok(None) => {
                    outcome.rejected.insert(symbol);
                }
                Err(error) => {
                    outcome.failed.push((vec![symbol], error));
                }
            }
        }
        outcome.complete = true;
        Ok(Fetched::from(outcome))
    }
}

fn parse_error(error: serde_json::Error) -> ProviderError {
    ProviderError::new(DataSource::Tencent, ErrorKind::Malformed(error.to_string()))
}

fn share_quote(http: &dyn Http, symbol: &str) -> Result<Option<SourceQuote>, ProviderError> {
    let text = super::wire::get(http, &format!("{QUOTE_URL}{symbol}"))?;
    let json: Value = serde_json::from_str(&text).map_err(parse_error)?;
    let Some(qt) = json
        .pointer(&format!("/data/{symbol}/qt/{symbol}"))
        .and_then(Value::as_array)
    else {
        return Ok(None);
    };
    let number = |index: usize| -> Option<f64> {
        match qt.get(index)? {
            Value::String(text) => text.trim().parse().ok(),
            Value::Number(value) => value.as_f64(),
            _ => None,
        }
    };
    let Some(price) = number(3).filter(|price| *price > 0.0) else {
        return Ok(None);
    };
    let previous_day_price = number(4).filter(|price| *price > 0.0);
    let timestamp_ms = qt.get(30).and_then(Value::as_str).and_then(beijing_ms);
    Ok(Some(SourceQuote {
        price,
        previous_day_price,
        timestamp_ms,
        ..SourceQuote::default()
    }))
}

fn futures_quote(http: &dyn Http, symbol: &str) -> Result<Option<SourceQuote>, ProviderError> {
    let days = futures_days(http, symbol)?;
    let Some(newest) = days.last() else {
        return Ok(None);
    };
    let previous = days.len().checked_sub(2).map(|index| days[index].close);
    Ok(Some(SourceQuote {
        price: newest.close,
        previous_day_price: previous,
        timestamp_ms: Some(newest.open_time),
        ..SourceQuote::default()
    }))
}
