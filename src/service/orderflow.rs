//! 订单流数据（Binance 永续）：K 线 + 主动买/卖、aggTrades 大单、L2 盘口、OI / 资金费率。
//! 与期权 GEX 完全分开；窗口是独立的 `ui::orderflow`。

use crate::clock::now_ms;
use crate::service::net::http::{self, Retry};
use crate::service::notify::Notify;
use crate::service::options::{fetch_candles, Asset, Candle, Timeframe};
use degenview_market_core::lock::lock;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const REFRESH_MS: i64 = 15_000;
const RETRY_MS: i64 = 8_000;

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
    /// 最近成交（含小单）。
    pub tape: Vec<LargeTrade>,
    /// 画在 K 线上的气泡（≥ $10K）。
    pub bubbles: Vec<LargeTrade>,
    pub asks: Vec<BookLevel>,
    pub bids: Vec<BookLevel>,
    /// 盘口 ±0.5% 内买盘金额占比（0–100）。
    pub bid_share: Option<f64>,
    /// ±0.25% / ±0.5% / ±1% 的买盘占比。
    pub imbalances: [f64; 3],
    pub spread_bps: Option<f64>,
    pub mid: Option<f64>,
    pub mark_price: Option<f64>,
    pub funding_rate: Option<f64>,
    pub open_interest: Option<f64>,
    pub high24: Option<f64>,
    pub low24: Option<f64>,
    pub quote_volume24: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub candles: Vec<Candle>,
    pub flow: OrderFlow,
    pub spot: f64,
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
            .name("binance-orderflow".to_owned())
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
    let candles = fetch_candles(asset, timeframe)?;
    let flow_5m = fetch_flow_5m(asset).unwrap_or((0.0, 0.0));
    let trades = fetch_agg_trades(asset).unwrap_or_default();
    let book = fetch_book(asset).unwrap_or_default();
    let stats = fetch_stats(asset).unwrap_or_default();
    let flow = build_flow(flow_5m, &trades, book, stats);
    let spot = candles.last().map_or(0.0, |candle| candle.close);
    Ok(Snapshot {
        candles,
        flow,
        spot,
        fetched_ms: now_ms(),
    })
}

fn num(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn positive(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value > 0.0)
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
    large_trades.truncate(40);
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
    let share = |pct: f64| -> Option<f64> {
        let mid = mid?;
        let bid_near: f64 = bids
            .iter()
            .filter(|(price, _)| *price >= mid * (1.0 - pct))
            .map(|(price, qty)| price * qty)
            .sum();
        let ask_near: f64 = asks
            .iter()
            .filter(|(price, _)| *price <= mid * (1.0 + pct))
            .map(|(price, qty)| price * qty)
            .sum();
        if bid_near + ask_near > 0.0 {
            Some(bid_near / (bid_near + ask_near) * 100.0)
        } else {
            None
        }
    };
    let imbalances = [
        share(0.0025).unwrap_or(50.0),
        share(0.005).unwrap_or(50.0),
        share(0.01).unwrap_or(50.0),
    ];
    let bid_share = mid.map(|_| imbalances[1]);
    let spread_bps = match (bids.first(), asks.first()) {
        (Some(bid), Some(ask)) if bid.0 + ask.0 > 0.0 => {
            let mid = (bid.0 + ask.0) / 2.0;
            Some((ask.0 - bid.0) / mid * 10000.0)
        }
        _ => None,
    };
    let print = |trade: &AggTrade| LargeTrade {
        time_ms: trade.time_ms,
        price: trade.price,
        qty: trade.qty,
        notional: trade.price * trade.qty,
        buy: !trade.buyer_is_maker,
    };
    let tape: Vec<LargeTrade> = trades.iter().rev().take(40).map(&print).collect();
    let bubbles: Vec<LargeTrade> = trades
        .iter()
        .rev()
        .filter(|trade| trade.price * trade.qty >= 10_000.0)
        .take(160)
        .map(print)
        .collect();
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
        tape,
        bubbles,
        asks: levels(&asks, 10),
        bids: levels(&bids, 10),
        bid_share,
        imbalances,
        spread_bps,
        mid,
        mark_price: stats.mark_price,
        funding_rate: stats.funding_rate,
        open_interest: stats.open_interest,
        high24: stats.high24,
        low24: stats.low24,
        quote_volume24: stats.quote_volume24,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_trades_and_the_wall_threshold_are_classified() {
        let trade = |price: f64, qty: f64, buyer_is_maker: bool| AggTrade {
            time_ms: 1000,
            price,
            qty,
            buyer_is_maker,
        };
        let book = RawBook {
            bids: vec![(100.0, 1.0), (99.9, 50.0)],
            asks: vec![(100.1, 1.0), (100.2, 1.0)],
        };
        let flow = build_flow(
            (500_000.0, 300_000.0),
            &[trade(100.0, 2000.0, false), trade(100.0, 10.0, true)],
            book,
            Stats::default(),
        );
        assert_eq!(flow.large_trades.len(), 1);
        assert!(flow.large_trades[0].buy);
        assert_eq!(flow.flow_5m_buy, 500_000.0);
        assert_eq!(flow.flow_5m_sell, 300_000.0);
        assert!(flow.bids[1].wall);
        assert_eq!(flow.asks.len(), 2);
        assert!(flow.bid_share.unwrap() > 50.0);
    }
}
