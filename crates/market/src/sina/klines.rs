//! Sina's raw daily bars: `CN_MarketData.getKLineData?symbol=sh600519&scale=240&ma=no&datalen=N`
//! answers a JSON list of `{day, open, high, low, close, volume}` newest N trading days at
//! unadjusted prices (volume in shares). No other timeframe or price basis is served.

use super::Sina;
use crate::error::{ErrorKind, ProviderError};
use crate::tencent::wire::{HEADERS, beijing_day_ms, get_for};
use crate::venue::candles::{CandleRequest, CandleSource, Span};
use degenview_market_core::market::grammar::tencent;
use degenview_market_core::{DataSource, Kline, Timeframe};
use serde_json::Value;

const KLINE_URL: &str =
    "https://money.finance.sina.com.cn/quotes_service/api/json_v2.php/CN_MarketData.getKLineData";
/// The most days `datalen` is asked for: enough for the whole A-share history.
const MAX_DAYS: usize = 10_000;
const DAY_MS: i64 = 86_400_000;

impl CandleSource for Sina {
    fn fetch_candles(&self, request: &CandleRequest<'_>) -> Result<Vec<Kline>, ProviderError> {
        if request.timeframe != Timeframe::DAY_1 {
            return Err(ProviderError::unsupported(DataSource::Sina, request.timeframe));
        }
        let id = request.symbol.as_str();
        if !(tencent::is_stock_code(id) || tencent::is_index(id)) {
            return Err(ProviderError::new(
                DataSource::Sina,
                ErrorKind::UnknownSymbol,
            ));
        }
        let now = self.clock.now_ms();
        // Trading days are about five in seven calendar days; the buffer covers long holidays.
        let calendar_days = |trading: usize| ((trading * 7) / 5 + 30).min(MAX_DAYS);
        let days = match request.span {
            Span::Latest(count) => calendar_days(count),
            Span::Between { start_ms, .. } => {
                let back = (now.saturating_sub(start_ms.max(0)) / DAY_MS).max(0) as usize;
                calendar_days(back).max(1)
            }
        };
        let url = format!("{KLINE_URL}?symbol={id}&scale=240&ma=no&datalen={days}");
        let text = get_for(self.http.as_ref(), DataSource::Sina, &url, &HEADERS)?;
        let mut candles = parse_rows(&text)?;
        match request.span {
            Span::Latest(count) => {
                if candles.len() > count {
                    candles.drain(..candles.len() - count);
                }
            }
            Span::Between {
                start_ms,
                end_ms,
                max,
            } => {
                candles.retain(|candle| {
                    candle.open_time >= start_ms && candle.open_time < end_ms
                });
                if candles.len() > max {
                    candles.drain(..candles.len() - max);
                }
            }
        }
        Ok(candles)
    }
}

fn parse_rows(text: &str) -> Result<Vec<Kline>, ProviderError> {
    let payload: Value = serde_json::from_str(text).map_err(|error| {
        ProviderError::new(
            DataSource::Sina,
            ErrorKind::Malformed(error.to_string()),
        )
    })?;
    let Some(rows) = payload.as_array() else {
        return Ok(Vec::new());
    };
    let mut candles = Vec::new();
    for row in rows {
        let Some(day) = row.get("day").and_then(Value::as_str) else {
            continue;
        };
        let number = |key: &str| -> Option<f64> {
            match row.get(key)? {
                Value::String(text) => text.trim().parse().ok(),
                Value::Number(value) => value.as_f64(),
                _ => None,
            }
        };
        let (Some(open), Some(high), Some(low), Some(close)) =
            (number("open"), number("high"), number("low"), number("close"))
        else {
            continue;
        };
        if open <= 0.0 || high <= 0.0 || low <= 0.0 || close <= 0.0 {
            continue;
        }
        let Some(open_time) = beijing_day_ms(day) else {
            continue;
        };
        candles.push(Kline {
            open_time,
            close_time: open_time + DAY_MS - 1,
            open,
            high,
            low,
            close,
            volume: number("volume").unwrap_or(0.0),
        });
    }
    candles.sort_by_key(|candle| candle.open_time);
    candles.dedup_by_key(|candle| candle.open_time);
    Ok(candles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sina_daily_rows_parse_into_raw_daily_candles() {
        let text = r#"[{"day":"2026-12-22","open":"1500.000","high":"1533.000","low":"1494.000","close":"1530.000","volume":"3748828"},{"day":"2026-12-23","open":"1527.000","high":"1539.750","low":"1520.000","close":"1530.000","volume":"3000000"}]"#;
        let candles = parse_rows(text).expect("parses");
        assert_eq!(candles.len(), 2);
        assert_eq!(candles[0].open, 1500.0);
        assert_eq!(candles[0].close, 1530.0);
        assert_eq!(candles[0].volume, 3_748_828.0);
        assert!(candles[0].open_time < candles[1].open_time);
    }

    #[test]
    fn zero_placeholder_rows_are_dropped() {
        let text = r#"[{"day":"2020-01-02","open":"0.000","high":"0.000","low":"0.000","close":"0.000","volume":"0"}]"#;
        assert!(parse_rows(text).expect("parses").is_empty());
    }
}
