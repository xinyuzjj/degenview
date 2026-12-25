//! Tencent's candles. Shares and indices: minute bars from `mkline`
//! (`param={id},m5,,{count}`), daily bars from `fqkline` (`param={id},day,{start},{end},{count},qfq`),
//! front-adjusted. Mainland futures (any id that is not an exchange share code) come from Sina's
//! futures feed instead: daily bars from `InnerFuturesNewService.getDailyKLine`, minute bars from
//! `getFewMinLine`. Rows are on the Beijing clock, oldest first. `mkline` and `getFewMinLine` take
//! no date window, so minute history is only the newest page: `before` filters it and a page
//! that comes back short ends the history there (`HistoryStart::Rolling`).

use super::wire::{beijing_any_ms, beijing_day_ms, beijing_ms, get, get_sina};
use super::Tencent;
use crate::candles::normalize;
use crate::error::{ErrorKind, ProviderError};
use crate::kline_endpoint::{self, KlineEndpoint};
use crate::paging::{HistoryStart, Paging};
use crate::ports::clock::Clock;
use crate::ports::http::Http;
use crate::venue::candles::{CandleRequest, CandleSource};
use degenview_market_core::calendar::civil_from_days;
use degenview_market_core::market::grammar::tencent::is_stock_code;
use degenview_market_core::{DataSource, Kline, Timeframe};
use serde_json::Value;
use std::time::Duration;

const MINUTE_URL: &str = "https://ifzq.gtimg.cn/appstock/app/kline/mkline";
const DAY_URL: &str = "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get";
const FUTURES_URL: &str = "https://stock2.finance.sina.com.cn/futures/api/jsonp.php/var%20_{code}=/InnerFuturesNewService";

const PAGING: Paging = Paging {
    page: 640,
    // Daily history reaches back to 1990 (about 8,800 sessions); minute APIs still stop at
    // their rolling page, a short answer ending the walk.
    max_candles: 12_000,
    // The HTTP port spaces this host's requests (Pace::Tencent), so the pager need not.
    pause: Duration::ZERO,
    history_start: HistoryStart::Rolling,
};

fn minute_key(base: Timeframe) -> Option<&'static str> {
    match base {
        Timeframe::MINUTE_1 => Some("m1"),
        Timeframe::MINUTE_5 => Some("m5"),
        Timeframe::MINUTE_15 => Some("m15"),
        Timeframe::MINUTE_30 => Some("m30"),
        Timeframe::HOUR_1 => Some("m60"),
        _ => None,
    }
}

fn minute_type(base: Timeframe) -> Option<&'static str> {
    match base {
        Timeframe::MINUTE_1 => Some("1"),
        Timeframe::MINUTE_5 => Some("5"),
        Timeframe::MINUTE_15 => Some("15"),
        Timeframe::MINUTE_30 => Some("30"),
        Timeframe::HOUR_1 => Some("60"),
        _ => None,
    }
}

struct Klines<'a> {
    http: &'a dyn Http,
}

impl KlineEndpoint for Klines<'_> {
    const SOURCE: DataSource = DataSource::Tencent;
    const PAGING: Paging = PAGING;

    fn page(
        &self,
        id: &str,
        base: Timeframe,
        limit: usize,
        before: Option<i64>,
    ) -> Result<Vec<Kline>, ProviderError> {
        let rows = if is_stock_code(id) {
            stock_rows(self.http, id, base, limit, before)?
        } else {
            futures_rows(self.http, id, base)?
        };
        let mut candles = normalize(rows);
        if let Some(before) = before {
            candles.retain(|candle| candle.open_time < before);
        }
        if candles.len() > limit {
            candles.drain(..candles.len() - limit);
        }
        Ok(candles)
    }
}

fn stock_rows(
    http: &dyn Http,
    id: &str,
    base: Timeframe,
    limit: usize,
    before: Option<i64>,
) -> Result<Vec<Kline>, ProviderError> {
    if base == Timeframe::DAY_1 {
        let end = before
            .map(|before| day_text(before.saturating_sub(1)))
            .unwrap_or_default();
        let url = format!("{DAY_URL}?param={id},day,,{end},{limit},qfq");
        let text = get(http, &url)?;
        let json: Value = serde_json::from_str(&text).map_err(parse_error)?;
        let data = json.pointer(&format!("/data/{id}")).ok_or_else(unknown)?;
        let list = data
            .get("qfqday")
            .or_else(|| data.get("day"))
            .and_then(Value::as_array)
            .ok_or_else(unknown)?;
        Ok(list.iter().filter_map(|row| parse_row(row, base)).collect())
    } else {
        let key = minute_key(base).ok_or_else(unknown)?;
        let url = format!("{MINUTE_URL}?param={id},{key},,{limit}");
        let text = get(http, &url)?;
        let json: Value = serde_json::from_str(&text).map_err(parse_error)?;
        let data = json.pointer(&format!("/data/{id}")).ok_or_else(unknown)?;
        let list = data.get(key).and_then(Value::as_array).ok_or_else(unknown)?;
        Ok(list.iter().filter_map(|row| parse_row(row, base)).collect())
    }
}

/// Sina's futures bars: the whole daily history (or the newest day of minute bars) in one answer,
/// JSON inside a JSONP wrapper: `var _RB0=([{...},...])`.
fn futures_rows(http: &dyn Http, id: &str, base: Timeframe) -> Result<Vec<Kline>, ProviderError> {
    let code = id.to_ascii_uppercase();
    let url = if base == Timeframe::DAY_1 {
        format!("{FUTURES_URL}.getDailyKLine?symbol={code}")
    } else {
        let kind = minute_type(base).ok_or_else(unknown)?;
        format!("{FUTURES_URL}.getFewMinLine?symbol={code}&type={kind}")
    };
    let text = get_sina(http, &url)?;
    let (start, end) = (text.find('[').ok_or_else(unknown)?, text.rfind(']').ok_or_else(unknown)?);
    let list: Value = serde_json::from_str(&text[start..=end]).map_err(parse_error)?;
    let list = list.as_array().ok_or_else(unknown)?;
    Ok(list
        .iter()
        .filter_map(|row| {
            let stamp = row.get("d")?.as_str()?;
            let open_time = if base == Timeframe::DAY_1 {
                beijing_day_ms(stamp)?
            } else {
                beijing_any_ms(stamp)?
            };
            let number = |key: &str| -> Option<f64> {
                match row.get(key)? {
                    Value::String(text) => text.parse().ok(),
                    Value::Number(value) => value.as_f64(),
                    _ => None,
                }
            };
            let close = number("c")?;
            if close <= 0.0 {
                return None;
            }
            Some(Kline {
                open_time,
                close_time: open_time + base.nominal_ms() - 1,
                open: number("o").unwrap_or(close),
                high: number("h").unwrap_or(close),
                low: number("l").unwrap_or(close),
                close,
                volume: number("v").unwrap_or(0.0),
            })
        })
        .collect())
}

/// The newest daily bars of a futures contract, for its quote when no live quote is readable.
pub(super) fn futures_days(http: &dyn Http, id: &str) -> Result<Vec<Kline>, ProviderError> {
    futures_rows(http, id, Timeframe::DAY_1)
}

fn parse_error(error: serde_json::Error) -> ProviderError {
    ProviderError::new(DataSource::Tencent, ErrorKind::Malformed(error.to_string()))
}

fn unknown() -> ProviderError {
    ProviderError::new(DataSource::Tencent, ErrorKind::UnknownSymbol)
}

fn day_text(ms: i64) -> String {
    let (year, month, day) = civil_from_days((ms + 8 * 3_600_000).div_euclid(86_400_000));
    format!("{year:04}-{month:02}-{day:02}")
}

fn number(row: &Value, index: usize) -> Option<f64> {
    match row.get(index)? {
        Value::String(text) => text.parse().ok(),
        Value::Number(value) => value.as_f64(),
        _ => None,
    }
}

fn parse_row(row: &Value, base: Timeframe) -> Option<Kline> {
    let stamp = row.get(0)?.as_str()?;
    let open_time = if base == Timeframe::DAY_1 {
        beijing_day_ms(stamp)?
    } else {
        beijing_ms(stamp)?
    };
    let open = number(row, 1)?;
    let close = number(row, 2)?;
    let high = number(row, 3)?;
    let low = number(row, 4)?;
    let volume = number(row, 5).unwrap_or(0.0);
    if close <= 0.0 {
        return None;
    }
    Some(Kline {
        open_time,
        close_time: open_time + base.nominal_ms() - 1,
        open,
        high,
        low,
        close,
        volume,
    })
}

impl CandleSource for Tencent {
    fn fetch_candles(&self, request: &CandleRequest<'_>) -> Result<Vec<Kline>, ProviderError> {
        kline_endpoint::candles(
            &Klines {
                http: self.http.as_ref(),
            },
            self.clock.now_ms(),
            request,
        )
    }
}
