//! 加密期权的 K 线数据：Binance 永续 K 线 + gexmonitor 的 GEX 价位和按行权价净 GEX。
//! 网络请求在后台线程里做，窗口只取缓存。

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
    M15,
    H1,
    H4,
    D1,
}

impl Timeframe {
    pub const ALL: [Self; 4] = [Self::M15, Self::H1, Self::H4, Self::D1];

    pub fn interval(self) -> &'static str {
        match self {
            Self::M15 => "15m",
            Self::H1 => "1h",
            Self::H4 => "4h",
            Self::D1 => "1d",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::M15 => "15m",
            Self::H1 => "1h",
            Self::H4 => "4h",
            Self::D1 => "1D",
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
    /// 该 K 线的成交额（USDT）。
    pub quote_volume: f64,
    /// 该 K 线主动买入的成交额（USDT）。
    pub taker_buy_quote: f64,
}

#[derive(Clone, Debug)]
pub struct LargeTrade {
    pub time_ms: i64,
    pub price: f64,
    pub qty: f64,
    pub notional: f64,
    pub buy: bool,
}

#[derive(Clone, Debug)]
pub struct BookLevel {
    pub price: f64,
    pub qty: f64,
    pub notional: f64,
    pub cumulative: f64,
    pub wall: bool,
}

#[derive(Clone, Debug, Default)]
pub struct OrderFlow {
    pub flow_5m_buy: f64,
    pub flow_5m_sell: f64,
    pub trades_per_sec: f64,
    pub avg_trade: f64,
    pub max_trade: f64,
    pub large_trades: Vec<LargeTrade>,
    pub asks: Vec<BookLevel>,
    pub bids: Vec<BookLevel>,
    /// 盘口 ±0.5% 内买盘金额占两边的比例（0–100）。
    pub bid_share: Option<f64>,
    pub mark_price: Option<f64>,
    pub funding_rate: Option<f64>,
    pub open_interest: Option<f64>,
    pub high24: Option<f64>,
    pub low24: Option<f64>,
    pub quote_volume24: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct ProfileRow {
    pub strike: f64,
    pub net: f64,
    pub call: f64,
    pub put: f64,
}

/// 一个资产的 GEX 快照；缺失的价位是 `None`，不是 0。
#[derive(Clone, Debug)]
pub struct Gex {
    pub spot: f64,
    pub flip: Option<f64>,
    pub p1: Option<f64>,
    pub p2: Option<f64>,
    pub n1: Option<f64>,
    pub n2: Option<f64>,
    pub max_pain: Option<f64>,
    pub em_high: Option<f64>,
    pub em_low: Option<f64>,
    pub total_gex: Option<f64>,
    pub dvol: Option<f64>,
    pub iv_percentile: Option<f64>,
    pub rows: Vec<ProfileRow>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub candles: Vec<Candle>,
    pub gex: Gex,
    pub flow: OrderFlow,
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

/// 当前资产/周期的快照；过期就在后台拉一次。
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
    let gex_url = format!(
        "https://gexmonitor.com/api/gex-latest?asset={}",
        asset.code()
    );
    let gex_text = http::get_text(
        &gex_url,
        &[
            ("User-Agent", "DegenView"),
            ("Accept", "application/json"),
        ],
        Retry::Transient,
    )
    .map_err(|error| format!("GEX 请求失败：{error}"))?;
    let gex = parse_gex(&gex_text)?;
    let kline_url = format!(
        "https://fapi.binance.com/fapi/v1/klines?symbol={}&interval={}&limit=400",
        asset.symbol(),
        timeframe.interval()
    );
    let kline_text = http::get_text(
        &kline_url,
        &[("User-Agent", "DegenView")],
        Retry::Transient,
    )
    .map_err(|error| format!("K 线请求失败：{error}"))?;
    let candles = parse_klines(&kline_text)?;
    if candles.is_empty() {
        return Err("K 线为空".to_owned());
    }
    let flow_5m = fetch_flow_5m(asset).unwrap_or((0.0, 0.0));
    let trades = fetch_agg_trades(asset).unwrap_or_default();
    let book = fetch_book(asset).unwrap_or_default();
    let stats = fetch_stats(asset).unwrap_or_default();
    let flow = build_flow(flow_5m, &trades, book, stats);
    Ok(Snapshot {
        candles,
        gex,
        flow,
        fetched_ms: now_ms(),
    })
}

struct RawBook {
    bids: Vec<(f64, f64)>,
    asks: Vec<(f64, f64)>,
}

impl Default for RawBook {
    fn default() -> Self {
        Self {
            bids: Vec::new(),
            asks: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Stats {
    mark_price: Option<f64>,
    funding_rate: Option<f64>,
    open_interest: Option<f64>,
    high24: Option<f64>,
    low24: Option<f64>,
    quote_volume24: Option<f64>,
}

struct AggTrade {
    time_ms: i64,
    price: f64,
    qty: f64,
    buyer_is_maker: bool,
}

/// 最近 5 根 1 分钟 K 线的主动买 / 主动卖成交额（USDT）。
fn fetch_flow_5m(asset: Asset) -> Result<(f64, f64), String> {
    let url = format!(
        "https://fapi.binance.com/fapi/v1/klines?symbol={}&interval=1m&limit=5",
        asset.symbol()
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("5m 主动流请求失败：{error}"))?;
    let root: Value = serde_json::from_str(&text).map_err(|error| format!("5m 主动流解析失败：{error}"))?;
    let mut buy = 0.0;
    let mut sell = 0.0;
    if let Some(rows) = root.as_array() {
        for row in rows {
            let Some(fields) = row.as_array() else { continue };
            if fields.len() < 11 {
                continue;
            }
            let quote = num(&fields[7]).unwrap_or(0.0);
            let taker_buy = num(&fields[10]).unwrap_or(0.0);
            buy += taker_buy;
            sell += (quote - taker_buy).max(0.0);
        }
    }
    Ok((buy, sell))
}

fn fetch_agg_trades(asset: Asset) -> Result<Vec<AggTrade>, String> {
    let url = format!(
        "https://fapi.binance.com/fapi/v1/aggTrades?symbol={}&limit=1000",
        asset.symbol()
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("逐笔成交请求失败：{error}"))?;
    let root: Value = serde_json::from_str(&text).map_err(|error| format!("逐笔成交解析失败：{error}"))?;
    let mut trades = Vec::new();
    if let Some(rows) = root.as_array() {
        for row in rows {
            let (Some(time_ms), Some(price), Some(qty)) = (
                num(&row["T"]).map(|value| value as i64),
                num(&row["p"]),
                num(&row["q"]),
            ) else {
                continue;
            };
            trades.push(AggTrade {
                time_ms,
                price,
                qty,
                buyer_is_maker: row["m"].as_bool().unwrap_or(false),
            });
        }
    }
    Ok(trades)
}

fn fetch_book(asset: Asset) -> Result<RawBook, String> {
    let url = format!(
        "https://fapi.binance.com/fapi/v1/depth?symbol={}&limit=100",
        asset.symbol()
    );
    let text = http::get_text(&url, &[("User-Agent", "DegenView")], Retry::Transient)
        .map_err(|error| format!("盘口请求失败：{error}"))?;
    let root: Value = serde_json::from_str(&text).map_err(|error| format!("盘口解析失败：{error}"))?;
    let parse = |key: &str| -> Vec<(f64, f64)> {
        root[key]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let fields = row.as_array()?;
                        if fields.len() < 2 {
                            return None;
                        }
                        Some((num(&fields[0])?, num(&fields[1])?))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(RawBook {
        bids: parse("bids"),
        asks: parse("asks"),
    })
}

fn fetch_stats(asset: Asset) -> Result<Stats, String> {
    let headers = [("User-Agent", "DegenView")];
    let premium_url = format!(
        "https://fapi.binance.com/fapi/v1/premiumIndex?symbol={}",
        asset.symbol()
    );
    let premium: Value = serde_json::from_str(
        &http::get_text(&premium_url, &headers, Retry::Transient)
            .map_err(|error| format!("资金费率请求失败：{error}"))?,
    )
    .map_err(|error| format!("资金费率解析失败：{error}"))?;
    let oi_url = format!(
        "https://fapi.binance.com/fapi/v1/openInterest?symbol={}",
        asset.symbol()
    );
    let oi: Value = serde_json::from_str(
        &http::get_text(&oi_url, &headers, Retry::Transient)
            .map_err(|error| format!("持仓量请求失败：{error}"))?,
    )
    .map_err(|error| format!("持仓量解析失败：{error}"))?;
    let ticker_url = format!(
        "https://fapi.binance.com/fapi/v1/ticker/24hr?symbol={}",
        asset.symbol()
    );
    let ticker: Value = serde_json::from_str(
        &http::get_text(&ticker_url, &headers, Retry::Transient)
            .map_err(|error| format!("24h 行情请求失败：{error}"))?,
    )
    .map_err(|error| format!("24h 行情解析失败：{error}"))?;
    Ok(Stats {
        mark_price: positive(num(&premium["markPrice"])),
        funding_rate: num(&premium["lastFundingRate"]),
        open_interest: positive(num(&oi["openInterest"])),
        high24: positive(num(&ticker["highPrice"])),
        low24: positive(num(&ticker["lowPrice"])),
        quote_volume24: positive(num(&ticker["quoteVolume"])),
    })
}

fn build_flow(
    (buy_5m, sell_5m): (f64, f64),
    trades: &[AggTrade],
    book: RawBook,
    stats: Stats,
) -> OrderFlow {
    let mut max_trade: f64 = 0.0;
    let mut total_notional: f64 = 0.0;
    let mut large_trades = Vec::new();
    let (first_time, last_time) = trades
        .iter()
        .fold((i64::MAX, i64::MIN), |(first, last), trade| {
            (first.min(trade.time_ms), last.max(trade.time_ms))
        });
    for trade in trades {
        let notional = trade.price * trade.qty;
        max_trade = max_trade.max(notional);
        total_notional += notional;
        if notional >= 100_000.0 {
            large_trades.push(LargeTrade {
                time_ms: trade.time_ms,
                price: trade.price,
                qty: trade.qty,
                notional,
                buy: !trade.buyer_is_maker,
            });
        }
    }
    large_trades.reverse();
    large_trades.truncate(30);
    let avg_trade = if trades.is_empty() {
        0.0
    } else {
        total_notional / trades.len() as f64
    };
    let span = if trades.len() > 1 && last_time > first_time {
        (last_time - first_time) as f64 / 1000.0
    } else {
        1.0
    };
    let trades_per_sec = trades.len() as f64 / span.max(1.0);

    let mut asks: Vec<(f64, f64)> = book.asks;
    let mut bids: Vec<(f64, f64)> = book.bids;
    asks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    bids.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mid = match (bids.first(), asks.first()) {
        (Some(bid), Some(ask)) => Some((bid.0 + ask.0) / 2.0),
        (Some(bid), None) => Some(bid.0),
        (None, Some(ask)) => Some(ask.0),
        _ => None,
    };
    let bid_share = mid.map(|mid| {
        let bid_near: f64 = bids
            .iter()
            .filter(|(price, _)| *price >= mid * 0.995)
            .map(|(price, qty)| price * qty)
            .sum();
        let ask_near: f64 = asks
            .iter()
            .filter(|(price, _)| *price <= mid * 1.005)
            .map(|(price, qty)| price * qty)
            .sum();
        if bid_near + ask_near > 0.0 {
            bid_near / (bid_near + ask_near) * 100.0
        } else {
            50.0
        }
    });
    let levels = |rows: &[(f64, f64)], take: usize| -> Vec<BookLevel> {
        let rows = &rows[..rows.len().min(take)];
        let notionals: Vec<f64> = rows.iter().map(|(price, qty)| price * qty).collect();
        let average = if notionals.is_empty() {
            0.0
        } else {
            notionals.iter().sum::<f64>() / notionals.len() as f64
        };
        let mut cumulative = 0.0;
        rows.iter()
            .zip(notionals.iter())
            .map(|((price, qty), notional)| {
                cumulative += notional;
                BookLevel {
                    price: *price,
                    qty: *qty,
                    notional: *notional,
                    cumulative,
                    wall: average > 0.0 && *notional > average * 2.2,
                }
            })
            .collect()
    };
    OrderFlow {
        flow_5m_buy: buy_5m,
        flow_5m_sell: sell_5m,
        trades_per_sec,
        avg_trade,
        max_trade,
        large_trades,
        asks: levels(&asks, 9),
        bids: levels(&bids, 9),
        bid_share,
        mark_price: stats.mark_price,
        funding_rate: stats.funding_rate,
        open_interest: stats.open_interest,
        high24: stats.high24,
        low24: stats.low24,
        quote_volume24: stats.quote_volume24,
    }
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
    let total = root
        .pointer("/profiles/total")
        .ok_or_else(|| "GEX 数据不含 profiles.total".to_owned())?;
    let walls = &total["walls"];
    let strike = |key: &str| positive(num(&walls[key]["strike"]));
    let meta = &total["meta"];
    let spot = positive(num(&root["asset_price"]).or_else(|| num(&meta["price"])))
        .ok_or_else(|| "GEX 数据不含资产价格".to_owned())?;
    let rows = total["chartData"]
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
    Ok(Gex {
        spot,
        flip: positive(num(&meta["flip"]).or_else(|| num(&root["flip_point"]))),
        p1: strike("p1"),
        p2: strike("p2"),
        n1: strike("n1"),
        n2: strike("n2"),
        max_pain: positive(num(&meta["mp"])),
        em_high: positive(num(&meta["expectedMove1d"]["max"])),
        em_low: positive(num(&meta["expectedMove1d"]["min"])),
        total_gex: num(&root["total_gex"]),
        dvol: positive(num(&root["dvol"])),
        iv_percentile: num(&root["iv_percentile"]),
        rows,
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
    fn a_gex_reply_gives_levels_and_the_strike_profile() {
        let reply = r#"{
            "asset_price": 49150.11,
            "total_gex": 11506216.44,
            "dvol": 60.76,
            "iv_percentile": 92.1,
            "profiles": {"total": {
                "walls": {
                    "p1": {"strike": 52000}, "p2": {"strike": 60000},
                    "n1": {"strike": 40000}, "n2": {"strike": 42000}
                },
                "meta": {
                    "flip": 49616.7, "mp": 52000,
                    "expectedMove1d": {"min": 47861.57, "max": 50331.2}
                },
                "chartData": [
                    {"strike": 50000, "netGex": 4380275, "callGex": 5000000, "putGex": -619725},
                    {"strike": 45000, "netGex": -1000, "callGex": 0, "putGex": -1000}
                ]
            }}
        }"#;
        let gex = parse_gex(reply).unwrap();
        assert_eq!(gex.spot, 49150.11);
        assert_eq!(gex.p1, Some(52000.0));
        assert_eq!(gex.n2, Some(42000.0));
        assert_eq!(gex.max_pain, Some(52000.0));
        assert_eq!(gex.em_low, Some(47861.57));
        assert_eq!(gex.em_high, Some(50331.2));
        assert_eq!(gex.rows.len(), 2);
        assert_eq!(gex.rows[0].net, 4380275.0);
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
