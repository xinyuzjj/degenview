//! Crypto options (Deribit, BTC/ETH): the chain is read whole, then each expiry is boiled down
//! to the handful of figures the panel shows. One refresh every minute, off the UI thread.

use crate::clock::now_ms;
use crate::service::net::http::{self, Retry};
use crate::service::notify::Notify;
use degenview_market_core::calendar::days_from_civil;
use degenview_market_core::lock::lock;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const REFRESH_MS: i64 = 60_000;
const RETRY_MS: i64 = 15_000;
const YEAR_MS: f64 = 365.25 * 24.0 * 3600.0 * 1000.0;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Asset {
    Btc,
    Eth,
}

impl Asset {
    pub fn code(self) -> &'static str {
        match self {
            Self::Btc => "BTC",
            Self::Eth => "ETH",
        }
    }
}

/// The figures of one expiry. Percentages are in vol points (50.0 = 50%).
#[derive(Clone, Debug)]
pub struct Expiry {
    pub at_ms: i64,
    pub code: String,
    pub days: f64,
    pub atm_iv: Option<f64>,
    pub pcr_volume: Option<f64>,
    pub pcr_oi: Option<f64>,
    pub max_pain: Option<f64>,
    /// Estimated dealer gamma exposure, USD millions per 1% move (calls positive, puts negative).
    pub gex_musd: Option<f64>,
    /// Put 25-delta IV minus call 25-delta IV, in vol points.
    pub skew_25d: Option<f64>,
    pub total_oi: f64,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub spot: f64,
    pub dvol: Option<f64>,
    pub dvol_percentile: Option<f64>,
    pub dvol_rank: Option<f64>,
    pub expiries: Vec<Expiry>,
    pub fetched_ms: i64,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub snapshot: Option<Arc<Snapshot>>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Default)]
struct Cached {
    snapshot: Option<Arc<Snapshot>>,
    fetched_ms: i64,
    attempted_ms: i64,
    fetching: bool,
    error: Option<String>,
}

static CACHE: LazyLock<Mutex<HashMap<Asset, Cached>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The latest figures for `asset`, starting a background refresh when they are old or missing.
pub fn view(asset: Asset, now: i64, notify: &Notify) -> View {
    let mut cache = lock(&CACHE);
    let entry = cache.entry(asset).or_default();
    let stale = entry.snapshot.is_none() || now - entry.fetched_ms > REFRESH_MS;
    let waited = now - entry.attempted_ms > (if entry.snapshot.is_some() { RETRY_MS } else { 0 });
    if stale && !entry.fetching && waited {
        entry.fetching = true;
        entry.attempted_ms = now;
        let notify = notify.clone();
        let _ = std::thread::Builder::new()
            .name("deribit-options".to_owned())
            .spawn(move || {
                let result = fetch(asset);
                let mut cache = lock(&CACHE);
                let entry = cache.entry(asset).or_default();
                entry.fetching = false;
                match result {
                    Ok(snapshot) => {
                        entry.fetched_ms = snapshot.fetched_ms;
                        entry.snapshot = Some(Arc::new(snapshot));
                        entry.error = None;
                    }
                    Err(error) => entry.error = Some(error),
                }
                drop(cache);
                notify.notify();
            });
    }
    View {
        snapshot: entry.snapshot.clone(),
        loading: entry.fetching,
        error: entry.error.clone(),
    }
}

#[derive(Deserialize)]
struct SummaryAnswer {
    #[serde(default)]
    result: Vec<Quote>,
}

#[derive(Clone, Debug, Deserialize)]
struct Quote {
    instrument_name: String,
    #[serde(default)]
    open_interest: Option<f64>,
    #[serde(default)]
    volume: Option<f64>,
    #[serde(default)]
    mark_iv: Option<f64>,
    #[serde(default)]
    underlying_price: Option<f64>,
}

struct Row<'a> {
    at_ms: i64,
    code: &'a str,
    strike: f64,
    is_call: bool,
    oi: f64,
    volume: f64,
    iv: Option<f64>,
}

#[derive(Deserialize)]
struct DvolAnswer {
    #[serde(default)]
    result: Option<DvolResult>,
}

#[derive(Deserialize)]
struct DvolResult {
    #[serde(default)]
    data: Vec<Vec<f64>>,
}

fn fetch(asset: Asset) -> Result<Snapshot, String> {
    let currency = asset.code();
    let url = format!(
        "https://www.deribit.com/api/v2/public/get_book_summary_by_currency?currency={currency}&kind=option"
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("Deribit 期权链请求失败：{error}"))?;
    let answer: SummaryAnswer =
        serde_json::from_str(&text).map_err(|error| format!("Deribit 期权链解析失败：{error}"))?;
    let now = now_ms();
    let (dvol, dvol_percentile, dvol_rank) = dvol_stats(currency, now).unwrap_or((None, None, None));
    Ok(compute(&answer.result, now, dvol, dvol_percentile, dvol_rank))
}

/// DVOL's last point and where it sits in the past year's daily closes.
fn dvol_stats(
    currency: &str,
    now: i64,
) -> Result<(Option<f64>, Option<f64>, Option<f64>), String> {
    let start = now - 365 * 24 * 3600 * 1000;
    let url = format!(
        "https://www.deribit.com/api/v2/public/get_volatility_index_data?currency={currency}&start_timestamp={start}&end_timestamp={now}&resolution=1D"
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("Deribit DVOL 请求失败：{error}"))?;
    let answer: DvolAnswer =
        serde_json::from_str(&text).map_err(|error| format!("Deribit DVOL 解析失败：{error}"))?;
    let closes: Vec<f64> = answer
        .result
        .map(|result| {
            result
                .data
                .into_iter()
                .filter_map(|row| row.get(4).copied())
                .filter(|value| value.is_finite() && *value > 0.0)
                .collect()
        })
        .unwrap_or_default();
    let Some(&latest) = closes.last() else {
        return Ok((None, None, None));
    };
    let low = closes.iter().copied().fold(f64::INFINITY, f64::min);
    let high = closes.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let below = closes.iter().filter(|&&value| value <= latest).count() as f64;
    let percentile = below / closes.len() as f64 * 100.0;
    let rank = (high > low).then(|| (latest - low) / (high - low) * 100.0);
    Ok((Some(latest), Some(percentile), rank))
}

fn parse_instrument(name: &str) -> Option<(i64, &str, f64, bool)> {
    let mut parts = name.split('-');
    let _asset = parts.next()?;
    let expiry = parts.next()?;
    let strike: f64 = parts.next()?.parse().ok()?;
    let kind = parts.next()?;
    let digits = expiry.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&digits) || expiry.len() != digits + 5 {
        return None;
    }
    let day: i64 = expiry[..digits].parse().ok()?;
    let month = match &expiry[digits..digits + 3] {
        "JAN" => 1,
        "FEB" => 2,
        "MAR" => 3,
        "APR" => 4,
        "MAY" => 5,
        "JUN" => 6,
        "JUL" => 7,
        "AUG" => 8,
        "SEP" => 9,
        "OCT" => 10,
        "NOV" => 11,
        "DEC" => 12,
        _ => return None,
    };
    let year = 2000 + expiry[digits + 3..].parse::<i64>().ok()?;
    let at_ms = days_from_civil(year, month, day) * 24 * 3600 * 1000 + 8 * 3600 * 1000;
    let is_call = match kind {
        "C" => true,
        "P" => false,
        _ => return None,
    };
    Some((at_ms, expiry, strike, is_call))
}

fn norm_cdf(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

/// Abramowitz–Stegun 7.1.26, plenty for a display figure.
fn erf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-x * x).exp();
    sign * y
}

/// `(delta, gamma)` of one contract under Black-Scholes, no rates or dividends.
fn greeks(spot: f64, strike: f64, iv: f64, t: f64, is_call: bool) -> Option<(f64, f64)> {
    if spot <= 0.0 || strike <= 0.0 || iv <= 0.0 || t <= 0.0 {
        return None;
    }
    let sigma = iv / 100.0;
    let root = sigma * t.sqrt();
    let d1 = ((spot / strike).ln() + 0.5 * sigma * sigma * t) / root;
    let density = (-0.5 * d1 * d1).exp() / (2.0 * std::f64::consts::PI).sqrt();
    let gamma = density / (spot * root);
    let delta = if is_call {
        norm_cdf(d1)
    } else {
        norm_cdf(d1) - 1.0
    };
    Some((delta, gamma))
}

fn compute(
    quotes: &[Quote],
    now: i64,
    dvol: Option<f64>,
    dvol_percentile: Option<f64>,
    dvol_rank: Option<f64>,
) -> Snapshot {
    let spot = {
        let prices: Vec<f64> = quotes
            .iter()
            .filter_map(|quote| quote.underlying_price)
            .filter(|price| price.is_finite() && *price > 0.0)
            .collect();
        if prices.is_empty() {
            0.0
        } else {
            prices.iter().sum::<f64>() / prices.len() as f64
        }
    };
    let mut by_expiry: HashMap<i64, Vec<Row<'_>>> = HashMap::new();
    for quote in quotes {
        let Some((at_ms, code, strike, is_call)) = parse_instrument(&quote.instrument_name) else {
            continue;
        };
        if at_ms <= now || strike <= 0.0 {
            continue;
        }
        by_expiry.entry(at_ms).or_default().push(Row {
            at_ms,
            code,
            strike,
            is_call,
            oi: quote.open_interest.unwrap_or(0.0).max(0.0),
            volume: quote.volume.unwrap_or(0.0).max(0.0),
            iv: quote.mark_iv.filter(|iv| *iv > 0.0),
        });
    }
    let mut expiries: Vec<Expiry> = by_expiry
        .into_values()
        .map(|rows| expiry_metrics(&rows, spot, now))
        .collect();
    expiries.sort_by_key(|expiry| expiry.at_ms);
    Snapshot {
        spot,
        dvol,
        dvol_percentile,
        dvol_rank,
        expiries,
        fetched_ms: now,
    }
}

fn expiry_metrics(rows: &[Row<'_>], spot: f64, now: i64) -> Expiry {
    let at_ms = rows.first().map_or(0, |row| row.at_ms);
    let code = rows.first().map_or(String::new(), |row| row.code.to_owned());
    let days = ((at_ms - now) as f64 / 86_400_000.0).max(0.0);
    let t = ((at_ms - now) as f64 / YEAR_MS).max(0.0);
    let mut call_oi = 0.0;
    let mut put_oi = 0.0;
    let mut call_vol = 0.0;
    let mut put_vol = 0.0;
    let mut max_pain = None;
    let mut gex = 0.0;
    let mut gex_any = false;
    let mut best_put: Option<(f64, f64)> = None;
    let mut best_call: Option<(f64, f64)> = None;
    for row in rows {
        if row.is_call {
            call_oi += row.oi;
            call_vol += row.volume;
        } else {
            put_oi += row.oi;
            put_vol += row.volume;
        }
        if let (Some(iv), Some((delta, gamma))) =
            (row.iv, greeks(spot, row.strike, row.iv.unwrap_or(0.0), t, row.is_call))
        {
            let sign = if row.is_call { 1.0 } else { -1.0 };
            gex += sign * gamma * row.oi * spot * spot * 0.01;
            gex_any = true;
            if row.is_call {
                if spot > 0.0 && (delta - 0.25).abs() < best_call.map_or(f64::INFINITY, |(d, _)| (d - 0.25).abs()) {
                    best_call = Some((delta, iv));
                }
            } else if (delta + 0.25).abs() < best_put.map_or(f64::INFINITY, |(d, _)| (d + 0.25).abs()) {
                best_put = Some((delta, iv));
            }
        }
    }
    let atm_iv = if spot > 0.0 {
        let nearest = rows
            .iter()
            .filter(|row| row.iv.is_some())
            .min_by(|a, b| {
                (a.strike - spot)
                    .abs()
                    .partial_cmp(&(b.strike - spot).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|row| row.strike);
        nearest.and_then(|strike| {
            let ivs: Vec<f64> = rows
                .iter()
                .filter(|row| (row.strike - strike).abs() < 1e-9)
                .filter_map(|row| row.iv)
                .collect();
            (!ivs.is_empty()).then(|| ivs.iter().sum::<f64>() / ivs.len() as f64)
        })
    } else {
        None
    };
    let strikes: Vec<f64> = {
        let mut strikes: Vec<f64> = rows.iter().map(|row| row.strike).collect();
        strikes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        strikes.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        strikes
    };
    if call_oi + put_oi > 0.0 && !strikes.is_empty() {
        let mut best: Option<(f64, f64)> = None;
        for &strike in &strikes {
            let mut pain = 0.0;
            for row in rows {
                let payoff = if row.is_call {
                    (strike - row.strike).max(0.0)
                } else {
                    (row.strike - strike).max(0.0)
                };
                pain += payoff * row.oi;
            }
            let closer = best.is_none_or(|(strike_best, pain_best)| {
                pain < pain_best - 1e-9
                    || ((pain - pain_best).abs() <= 1e-9
                        && (strike - spot).abs() < (strike_best - spot).abs())
            });
            if closer {
                best = Some((strike, pain));
            }
        }
        max_pain = best.map(|(strike, _)| strike);
    }
    Expiry {
        at_ms,
        code,
        days,
        atm_iv,
        pcr_volume: (put_vol > 0.0).then(|| call_vol / put_vol),
        pcr_oi: (put_oi > 0.0).then(|| call_oi / put_oi),
        max_pain,
        gex_musd: gex_any.then(|| gex / 1_000_000.0),
        skew_25d: best_put.zip(best_call).map(|((_, put), (_, call))| put - call),
        total_oi: call_oi + put_oi,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(name: &str, oi: f64, volume: f64, iv: f64) -> Quote {
        Quote {
            instrument_name: name.to_owned(),
            open_interest: Some(oi),
            volume: Some(volume),
            mark_iv: Some(iv),
            underlying_price: Some(100.0),
        }
    }

    #[test]
    fn a_chain_boils_down_to_pcr_max_pain_and_skew() {
        let now = days_from_civil(2026, 12, 24) * 86_400_000;
        let quotes = vec![
            quote("BTC-29JAN27-100-C", 10.0, 20.0, 50.0),
            quote("BTC-29JAN27-100-P", 20.0, 10.0, 55.0),
            quote("BTC-29JAN27-110-C", 5.0, 2.0, 45.0),
            quote("BTC-29JAN27-90-P", 5.0, 4.0, 60.0),
        ];
        let snapshot = compute(&quotes, now, Some(48.0), Some(70.0), Some(65.0));
        assert!((snapshot.spot - 100.0).abs() < 1e-9);
        let expiry = &snapshot.expiries[0];
        assert_eq!(expiry.code, "29JAN27");
        assert!((expiry.pcr_oi.unwrap() - 0.6).abs() < 1e-9);
        assert!((expiry.pcr_volume.unwrap() - 22.0 / 14.0).abs() < 1e-9);
        assert_eq!(expiry.max_pain, Some(100.0));
        assert!((expiry.skew_25d.unwrap() - 15.0).abs() < 1.5);
        assert!(expiry.gex_musd.unwrap().is_finite());
        assert_eq!(expiry.total_oi, 40.0);
    }

    #[test]
    fn an_unparseable_or_expired_contract_is_skipped() {
        let now = days_from_civil(2026, 12, 24) * 86_400_000;
        let quotes = vec![
            quote("BTC-USA-100-C", 1.0, 1.0, 50.0),
            quote("BTC-01JAN26-100-C", 1.0, 1.0, 50.0),
        ];
        assert!(compute(&quotes, now, None, None, None).expiries.is_empty());
    }
}
