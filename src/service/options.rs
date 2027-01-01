//! 加密期权数据：gexmonitor 的 GEX 价位 / 分期限 profile / 净 GEX 分布，以及 Binance 永续 K 线。
//! 期权窗口只读这里；订单流有独立的 `service::orderflow`。

use crate::clock::now_ms;
use crate::service::net::http::{self, Retry};
use crate::service::notify::Notify;
use degenview_market_core::lock::lock;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const REFRESH_MS: i64 = 15_000;
const RETRY_MS: i64 = 8_000;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Asset {
    Btc,
    Eth,
    Sol,
}

impl Asset {
    pub const ALL: [Self; 3] = [Self::Btc, Self::Eth, Self::Sol];

    pub fn code(self) -> &'static str {
        match self {
            Self::Btc => "BTC",
            Self::Eth => "ETH",
            Self::Sol => "SOL",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Btc => "BTCUSDT",
            Self::Eth => "ETHUSDT",
            Self::Sol => "SOLUSDT",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Timeframe {
    M1,
    M5,
    M15,
    H1,
    H4,
    D1,
}

impl Timeframe {
    pub const ALL: [Self; 6] = [Self::M1, Self::M5, Self::M15, Self::H1, Self::H4, Self::D1];

    pub fn interval(self) -> &'static str {
        match self {
            Self::M1 => "1m",
            Self::M5 => "5m",
            Self::M15 => "15m",
            Self::H1 => "1h",
            Self::H4 => "4h",
            Self::D1 => "1d",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::M1 => "1m",
            Self::M5 => "5m",
            Self::M15 => "15m",
            Self::H1 => "1h",
            Self::H4 => "4h",
            Self::D1 => "1D",
        }
    }

    pub fn seconds(self) -> i64 {
        match self {
            Self::M1 => 60,
            Self::M5 => 300,
            Self::M15 => 900,
            Self::H1 => 3600,
            Self::H4 => 14_400,
            Self::D1 => 86_400,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Candle {
    pub open_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    /// 成交额（USDT）。
    pub quote_volume: f64,
    /// 主动买入成交额（USDT）。
    pub taker_buy_quote: f64,
}

#[derive(Clone, Debug)]
pub struct ProfileRow {
    pub strike: f64,
    pub net: f64,
    pub call: f64,
    pub put: f64,
}

#[derive(Clone, Debug)]
pub struct GexProfile {
    pub key: &'static str,
    pub label: &'static str,
    pub flip: Option<f64>,
    pub p1: Option<f64>,
    pub p2: Option<f64>,
    pub n1: Option<f64>,
    pub n2: Option<f64>,
    pub max_pain: Option<f64>,
    pub em_high: Option<f64>,
    pub em_low: Option<f64>,
    pub rows: Vec<ProfileRow>,
}

#[derive(Clone, Debug)]
pub struct Gex {
    pub spot: f64,
    pub total_gex: Option<f64>,
    pub dvol: Option<f64>,
    pub iv_percentile: Option<f64>,
    pub profiles: Vec<GexProfile>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub candles: Vec<Candle>,
    pub gex: Gex,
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

type Key = (Asset, Timeframe);
static CACHE: LazyLock<Mutex<HashMap<Key, Cached>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn view(asset: Asset, timeframe: Timeframe, now: i64, notify: &Notify) -> View {
    let mut cache = lock(&CACHE);
    let entry = cache.entry((asset, timeframe)).or_default();
    let stale = entry.snapshot.is_none() || now - entry.fetched_ms > REFRESH_MS;
    let waited = now - entry.attempted_ms > (if entry.snapshot.is_some() { RETRY_MS } else { 0 });
    if stale && !entry.fetching && waited {
        entry.fetching = true;
        entry.attempted_ms = now;
        let notify = notify.clone();
        let _ = std::thread::Builder::new()
            .name("options-gex".to_owned())
            .spawn(move || {
                let result = fetch(asset, timeframe);
                let mut cache = lock(&CACHE);
                let entry = cache.entry((asset, timeframe)).or_default();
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

fn fetch(asset: Asset, timeframe: Timeframe) -> Result<Snapshot, String> {
    let url = format!(
        "https://gexmonitor.com/api/gex-latest?asset={}",
        asset.code()
    );
    let text = http::get_text(
        &url,
        &[
            ("User-Agent", "DegenView"),
            ("Accept", "application/json"),
        ],
        Retry::Transient,
    )
    .map_err(|error| format!("GEX 请求失败：{error}"))?;
    let gex = parse_gex(&text)?;
    let candles = fetch_candles(asset, timeframe)?;
    Ok(Snapshot {
        candles,
        gex,
        fetched_ms: now_ms(),
    })
}

/// Binance 永续 K 线（期权按内置的三个资产取）。
pub(crate) fn fetch_candles(asset: Asset, timeframe: Timeframe) -> Result<Vec<Candle>, String> {
    fetch_candles_for(asset.symbol(), timeframe)
}

/// 任意 Binance 永续合约的 K 线，订单流窗口复用。
pub(crate) fn fetch_candles_for(symbol: &str, timeframe: Timeframe) -> Result<Vec<Candle>, String> {
    let url = format!(
        "https://fapi.binance.com/fapi/v1/klines?symbol={}&interval={}&limit=400",
        symbol,
        timeframe.interval()
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("K 线请求失败：{error}"))?;
    let candles = parse_klines(&text)?;
    if candles.is_empty() {
        return Err("K 线为空".to_owned());
    }
    Ok(candles)
}

/// 1 分钟 K 线：订单流在 1h/4h/1d 周期里用它们铺满当前这一根 K 线。
pub(crate) fn fetch_1m_klines(symbol: &str, limit: usize) -> Result<Vec<Candle>, String> {
    let url = format!(
        "https://fapi.binance.com/fapi/v1/klines?symbol={}&interval=1m&limit={}",
        symbol,
        limit.clamp(1, 1500)
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("1m K 线请求失败：{error}"))?;
    parse_klines(&text)
}

fn num(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn positive(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value > 0.0)
}

fn parse_gex(text: &str) -> Result<Gex, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("GEX 解析失败：{error}"))?;
    let spot = positive(num(&root["asset_price"]))
        .ok_or_else(|| "GEX 数据不含资产价格".to_owned())?;
    let keys = [
        ("total", "全部"),
        ("0dte", "当日"),
        ("weekly", "周"),
        ("monthly", "月"),
        ("quarterly", "季"),
    ];
    let mut profiles = Vec::new();
    for (key, label) in keys {
        let Some(profile) = root.pointer(&format!("/profiles/{key}")) else {
            continue;
        };
        let walls = &profile["walls"];
        let strike = |name: &str| positive(num(&walls[name]["strike"]));
        let meta = &profile["meta"];
        let rows = profile["chartData"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let strike = positive(num(&row["strike"]))?;
                        Some(ProfileRow {
                            strike,
                            net: num(&row["netGex"]).unwrap_or(0.0),
                            call: num(&row["callGex"]).unwrap_or(0.0),
                            put: num(&row["putGex"]).unwrap_or(0.0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        profiles.push(GexProfile {
            key,
            label,
            flip: positive(num(&meta["flip"])).or_else(|| {
                (key == "total")
                    .then(|| positive(num(&root["flip_point"])))
                    .flatten()
            }),
            p1: strike("p1"),
            p2: strike("p2"),
            n1: strike("n1"),
            n2: strike("n2"),
            max_pain: positive(num(&meta["mp"])),
            em_high: positive(num(&meta["expectedMove1d"]["max"])),
            em_low: positive(num(&meta["expectedMove1d"]["min"])),
            rows,
        });
    }
    if profiles.is_empty() {
        return Err("GEX 数据不含 profiles".to_owned());
    }
    Ok(Gex {
        spot,
        total_gex: num(&root["total_gex"]),
        dvol: positive(num(&root["dvol"])),
        iv_percentile: num(&root["iv_percentile"]),
        profiles,
    })
}

fn parse_klines(text: &str) -> Result<Vec<Candle>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("K 线解析失败：{error}"))?;
    let rows = root
        .as_array()
        .ok_or_else(|| "K 线响应不是数组".to_owned())?;
    let mut candles = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(fields) = row.as_array() else {
            continue;
        };
        if fields.len() < 6 {
            continue;
        }
        let Some(open_ms) = num(&fields[0]).map(|value| value as i64) else {
            continue;
        };
        let (Some(open), Some(high), Some(low), Some(close), Some(volume)) = (
            num(&fields[1]),
            num(&fields[2]),
            num(&fields[3]),
            num(&fields[4]),
            num(&fields[5]),
        ) else {
            continue;
        };
        candles.push(Candle {
            open_ms,
            open,
            high,
            low,
            close,
            volume,
            quote_volume: fields.get(7).and_then(num).unwrap_or(0.0),
            taker_buy_quote: fields.get(10).and_then(num).unwrap_or(0.0),
        });
    }
    Ok(candles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gex_reply_gives_profiles_and_levels() {
        let reply = r#"{
            "asset_price": 49150.11,
            "total_gex": 11506216.44,
            "dvol": 60.76,
            "iv_percentile": 92.1,
            "profiles": {
                "total": {
                    "walls": {
                        "p1": {"strike": 52000}, "p2": {"strike": 60000},
                        "n1": {"strike": 40000}, "n2": {"strike": 42000}
                    },
                    "meta": {
                        "flip": 49616.7, "mp": 52000,
                        "expectedMove1d": {"min": 47861.57, "max": 50331.2}
                    },
                    "chartData": [
                        {"strike": 50000, "netGex": 4380275, "callGex": 5000000, "putGex": -619725}
                    ]
                },
                "0dte": {
                    "walls": {"p1": {"strike": 50000}, "n1": {"strike": 49000}},
                    "meta": {"flip": 49632.3},
                    "chartData": []
                }
            }
        }"#;
        let gex = parse_gex(reply).unwrap();
        assert_eq!(gex.spot, 49150.11);
        assert_eq!(gex.profiles.len(), 2);
        assert_eq!(gex.profiles[0].p1, Some(52000.0));
        assert_eq!(gex.profiles[0].max_pain, Some(52000.0));
        assert_eq!(gex.profiles[1].key, "0dte");
        assert_eq!(gex.profiles[1].flip, Some(49632.3));
        assert_eq!(gex.profiles[0].rows.len(), 1);
    }

    #[test]
    fn klines_become_candles() {
        let reply = r#"[
            [1798767000000, "49182.80", "49209.30", "49099.20", "49184.60", "931.358", 1798767899999]
        ]"#;
        let candles = parse_klines(reply).unwrap();
        assert_eq!(candles.len(), 1);
        assert_eq!(candles[0].open_ms, 1798767000000);
        assert_eq!(candles[0].open, 49182.8);
        assert_eq!(candles[0].high, 49209.3);
        assert_eq!(candles[0].low, 49099.2);
        assert_eq!(candles[0].close, 49184.6);
        assert_eq!(candles[0].volume, 931.358);
    }
}
