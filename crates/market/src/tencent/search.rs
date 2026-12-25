//! Tencent's suggestion box: `smartbox.gtimg.cn/s3/?t=all&q=` answers a `v_hint` string of
//! `^`-separated hits `market~code~name~pinyin~type`, the name JSON-unicode-escaped. Shares
//! (`GP-A…`), indices (`ZS`) and funds (`ETF`) are kept. Mainland futures come from Eastmoney's
//! suggest (`searchapi.eastmoney.com/api/suggest/get`, JSON, `Classify == "Futures"`): its `Code`
//! (`rb2701`) is the contract code Sina's futures feed takes.

use super::wire::{encode, get};
use super::Tencent;
use crate::error::ProviderError;
use crate::venue::search::{Found, SearchResult, SymbolSearch};
use degenview_market_core::DataSource;
use serde_json::Value;

const SEARCH_URL: &str = "https://smartbox.gtimg.cn/s3/?t=all&q=";
const FUTURES_URL: &str = "https://searchapi.eastmoney.com/api/suggest/get?type=14&count=20&token=D43BF722C8E33BDC906FB84D85E326E8&input=";

impl SymbolSearch for Tencent {
    fn search_tickers(&self, query: &str) -> Result<Found, ProviderError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Found::none());
        }
        let encoded = encode(query);
        let text = get(self.http.as_ref(), &format!("{SEARCH_URL}{encoded}"))?;
        let mut hits = parse_hint(&text, DataSource::Tencent);
        if let Ok(futures) = get(self.http.as_ref(), &format!("{FUTURES_URL}{encoded}")) {
            hits.extend(parse_futures(&futures));
        }
        Ok(Found::answered(hits))
    }
}

pub(crate) fn parse_hint(text: &str, source: DataSource) -> Vec<SearchResult> {
    let Some(start) = text.find('"') else {
        return Vec::new();
    };
    let Some(end) = text.rfind('"') else {
        return Vec::new();
    };
    if end <= start {
        return Vec::new();
    }
    let hint = unescape(&text[start + 1..end]);
    if hint == "N" {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for entry in hint.split('^') {
        let fields: Vec<&str> = entry.split('~').collect();
        let [market, code, name, _, kind, ..] = fields.as_slice() else {
            continue;
        };
        let etf = *kind == "ETF";
        if !(*kind == "ZS" || etf || kind.starts_with("GP-A")) {
            continue;
        }
        if !["sh", "sz", "bj"].contains(market) {
            continue;
        }
        let full = format!("{market}{code}");
        let symbol = format!("{code} — {name}");
        hits.push(SearchResult::new(source, symbol, full).fund(etf));
    }
    hits
}

fn parse_futures(text: &str) -> Vec<SearchResult> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(rows) = json
        .pointer("/QuotationCodeTable/Data")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for row in rows {
        if row.get("Classify").and_then(Value::as_str) != Some("Futures") {
            continue;
        }
        let Some(code) = row.get("Code").and_then(Value::as_str) else {
            continue;
        };
        let name = row.get("Name").and_then(Value::as_str).unwrap_or(code);
        let code = code.trim().to_ascii_lowercase();
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let symbol = format!("{name} — {code}");
        hits.push(SearchResult::new(DataSource::Tencent, symbol, code));
    }
    hits
}

/// Undo the `\uXXXX` escapes the suggestion box writes its names in.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("\\u") {
        out.push_str(before);
        match after.get(..4).and_then(|hex| u32::from_str_radix(hex, 16).ok()) {
            Some(code) => {
                if let Some(ch) = char::from_u32(code) {
                    out.push(ch);
                }
                rest = after.get(4..).unwrap_or("");
            }
            None => rest = after,
        }
    }
    out.push_str(rest);
    out
}
