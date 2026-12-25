//! The plain HTTP GET Tencent's endpoints share, and the bits the parsers share: a Beijing wall
//! clock to UTC milliseconds, and percent-encoding a query.

use crate::error::ProviderError;
use crate::ports::http::{Http, Pace, Request, Retry};
use degenview_market_core::DataSource;

pub(super) const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub(crate) const HEADERS: [(&str, &str); 1] = [("User-Agent", USER_AGENT)];

pub(super) fn get(http: &dyn Http, url: &str) -> Result<String, ProviderError> {
    get_for(http, DataSource::Tencent, url, &HEADERS)
}

/// A GET read as `source`'s, with headers of the caller's choosing.
pub(crate) fn get_for(
    http: &dyn Http,
    source: DataSource,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<String, ProviderError> {
    let request = Request::get(url).headers(headers).retry(Retry::Never);
    let request = match source {
        DataSource::Sina => request.paced(Pace::Sina),
        _ => request.paced(Pace::Tencent),
    };
    http.fetch(source, &request)
}

/// Sina's endpoints (the futures feed) want a finance.sina.com.cn referer beside the user agent.
pub(super) const SINA_HEADERS: [(&str, &str); 2] = [
    ("User-Agent", USER_AGENT),
    ("Referer", "https://finance.sina.com.cn/"),
];

pub(super) fn get_sina(http: &dyn Http, url: &str) -> Result<String, ProviderError> {
    let request = Request::get(url)
        .headers(&SINA_HEADERS)
        .retry(Retry::Never)
        .paced(Pace::Sina);
    http.fetch(DataSource::Tencent, &request)
}

/// `text` percent-encoded for a query string: UTF-8 bytes outside the unreserved set.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The UTC milliseconds of a Beijing wall clock written `YYYYMMDDHHMM` or `YYYYMMDDHHMMSS`.
pub(super) fn beijing_ms(stamp: &str) -> Option<i64> {
    let stamp = stamp.trim();
    let (date, time) = stamp.split_at_checked(8)?;
    let number = |text: &str| -> Option<i64> { text.parse().ok() };
    let year: i64 = number(date.get(0..4)?)?;
    let month: i64 = number(date.get(4..6)?)?;
    let day: i64 = number(date.get(6..8)?)?;
    let (hour, minute, second): (i64, i64, i64) = match time.len() {
        4 => (number(time.get(0..2)?)?, number(time.get(2..4)?)?, 0),
        6 => (
            number(time.get(0..2)?)?,
            number(time.get(2..4)?)?,
            number(time.get(4..6)?)?,
        ),
        _ => return None,
    };
    let text = format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}");
    let wall = degenview_market_core::calendar::parse_timestamp(&text)?;
    Some(degenview_market_core::market::bucket::CHINA_ZONE.utc_ms(wall))
}

/// The UTC milliseconds of a Beijing wall clock written `YYYY-MM-DD HH:MM:SS` (Sina's shape).
pub(super) fn beijing_any_ms(stamp: &str) -> Option<i64> {
    let wall = degenview_market_core::calendar::parse_timestamp(stamp.trim())?;
    Some(degenview_market_core::market::bucket::CHINA_ZONE.utc_ms(wall))
}

/// The UTC milliseconds of a Beijing calendar date written `YYYY-MM-DD`, at Beijing midnight.
pub(crate) fn beijing_day_ms(date: &str) -> Option<i64> {
    let wall = degenview_market_core::calendar::parse_timestamp(date.trim())?;
    Some(degenview_market_core::market::bucket::CHINA_ZONE.utc_ms(wall))
}
