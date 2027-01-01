//! 独立的「订单流」窗口：只显示当前时间段的【一根 K 线】，把参考页那种 1 秒网格的逐笔盘口
//! 热力图、价格线、大单气泡、右侧成交量/深度分布、POC、底部 CVD/Delta 都画在这根 K 线上。

use crate::clock::now_ms;
use crate::host::depth::DepthHost;
use crate::service::notify::Notify;
use crate::service::options::Timeframe;
use crate::service::orderflow::{self, LargeTrade, OrderFlow, Snapshot};
use crate::ui::market_flow::{self, BookBody, BookFeed, MarketFlowState, Mode};
use crate::ui::{kit, theme};
use degenview_market_core::depth::{DepthMarket, DepthSnapshot, View as DepthView};
use degenview_market_core::exchange::{Exchange, ExchangeMarket, Market};
use degenview_market_core::taker_flow::Taker;
use degenview_market_core::lock::lock;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke, Ui,
    pos2, vec2,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const PRICE_AXIS: f32 = 78.0;
const LEFT_GUTTER: f32 = 76.0;
const PROFILE_GAP: f32 = 10.0;
const PROFILE_WIDTH: f32 = 170.0;
const TIME_AXIS: f32 = 24.0;
const TOP_RESERVE: f32 = 46.0;
const CVD_HEIGHT: f32 = 104.0;
const BG: Color32 = Color32::from_rgb(10, 13, 19);

struct HeatRow {
    price: f64,
    bid: f64,
    ask: f64,
}

struct HeatFrame {
    ts_ms: i64,
    rows: Vec<HeatRow>,
}

struct State {
    symbol: String,
    timeframe: Timeframe,
    market_flow: MarketFlowState,
    heat_period: i64,
    heat: VecDeque<HeatFrame>,
    last_sample_ms: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            symbol: "BTCUSDT".to_owned(),
            timeframe: Timeframe::M5,
            market_flow: MarketFlowState {
                mode: Mode::Book,
                ..Default::default()
            },
            heat_period: 0,
            heat: VecDeque::new(),
            last_sample_ms: 0,
        }
    }
}

static OPEN: AtomicBool = AtomicBool::new(true);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("degenview-orderflow")
}

pub fn open(ctx: &egui::Context) {
    OPEN.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

pub fn sync_viewport(ctx: &egui::Context, depth: &DepthHost) {
    if !OPEN.load(Ordering::SeqCst) {
        return;
    }
    let builder = crate::ui::window::chrome::branded(
        egui::ViewportBuilder::default()
            .with_title("订单流 · 当前K线 1s盘口热力图")
            .with_inner_size([1500.0, 860.0])
            .with_min_inner_size([1100.0, 600.0]),
    );
    let depth = depth.clone();
    ctx.show_viewport_deferred(viewport_id(), builder, move |ui, _class| show(ui, &depth));
}

fn show(ui: &mut Ui, depth_host: &DepthHost) {
    if ui.input(|input| input.viewport().close_requested()) {
        OPEN.store(false, Ordering::SeqCst);
        return;
    }
    let mut state = lock(&STATE);
    ui.ctx().request_repaint_after(Duration::from_millis(400));
    let notify = Notify::from(ui.ctx());
    let view = orderflow::view(&state.symbol, state.timeframe, now_ms(), &notify);

    egui::Panel::top("orderflow-top")
        .exact_size(46.0)
        .frame(
            egui::Frame::new()
                .fill(BG)
                .inner_margin(egui::Margin::ZERO),
        )
        .show(ui, |ui| header(ui, &mut state));
    if let Some(snapshot) = view.snapshot.as_deref() {
        let market = DepthMarket {
            venue: ExchangeMarket::new(Exchange::Binance, Market::Perpetual),
            symbol: state.symbol.clone(),
            quote: Some("USDT".to_owned()),
        };
        state.market_flow.mode = Mode::Book;
        state.market_flow.book.follow(Some(&market));
        let depth = depth_host.watch(ui.ctx(), &market, state.market_flow.book.view());
        egui::Panel::right("orderflow-side")
            .resizable(true)
            .default_size(350.0)
            .min_size(300.0)
            .max_size(440.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(12, 15, 22))
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ui, |ui| {
                side_panel(ui, &mut state, snapshot, &depth, &market, view.error.as_deref());
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| {
                chart(ui, &mut state, snapshot, &depth, view.error.as_deref());
            });
    } else {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| {
                ui.add_space(64.0);
                ui.vertical_centered(|ui| {
                    if let Some(error) = view.error.as_deref() {
                        ui.label(kit::text(
                            error,
                            kit::size::CALLOUT,
                            kit::REGULAR,
                            theme::text_secondary(),
                        ));
                    } else {
                        ui.spinner();
                        ui.label(kit::text(
                            "正在拉取当前 K 线逐笔成交与 1s 盘口…",
                            kit::size::CALLOUT,
                            kit::REGULAR,
                            theme::text_secondary(),
                        ));
                    }
                });
            });
    }
}

fn header(ui: &mut Ui, state: &mut State) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, 46.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(14.0);
            ui.label(kit::text("订单流", 16.0, kit::SEMIBOLD, theme::text_primary()));
            ui.add_space(14.0);
            let mut symbols = orderflow::symbols(&Notify::from(ui.ctx()));
            if symbols.is_empty() {
                symbols = ["BTCUSDT", "ETHUSDT", "SOLUSDT"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
            }
            if !symbols.iter().any(|symbol| symbol == &state.symbol) {
                symbols.insert(0, state.symbol.clone());
            }
            let selected = symbols
                .iter()
                .position(|symbol| symbol == &state.symbol)
                .unwrap_or(0);
            ui.label(kit::text(
                "合约",
                kit::size::CAPTION,
                kit::REGULAR,
                theme::text_tertiary(),
            ));
            if let Some(picked) = kit::menu_picker(ui, 140.0, &symbols, selected, true)
                && symbols[picked] != state.symbol
            {
                state.symbol = symbols[picked].clone();
                state.heat.clear();
                state.heat_period = 0;
            }
            ui.add_space(10.0);
            let mut timeframe = state.timeframe;
            use Timeframe::{D1, H1, H4, M1, M15, M5};
            kit::segmented(
                ui,
                ui.make_persistent_id("orderflow-timeframe"),
                &[
                    (M1, "1分钟"),
                    (M5, "5分钟"),
                    (M15, "15分钟"),
                    (H1, "1小时"),
                    (H4, "4小时"),
                    (D1, "1日"),
                ],
                &mut timeframe,
            );
            if timeframe != state.timeframe {
                state.timeframe = timeframe;
                state.heat.clear();
                state.heat_period = 0;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                ui.label(kit::text(
                    "实时 1s · 当前一根K线 · Binance 永续 L2/逐笔 WebSocket",
                    kit::size::CAPTION,
                    kit::REGULAR,
                    theme::text_tertiary(),
                ));
            });
        },
    );
}

fn sample_heat(state: &mut State, snapshot: &Snapshot, depth: &DepthSnapshot, now: i64) {
    let period = &snapshot.period;
    if state.heat_period != period.open_ms {
        state.heat.clear();
        state.heat_period = period.open_ms;
        state.last_sample_ms = 0;
    }
    if !state.heat.is_empty() && now - state.last_sample_ms < 1000 {
        return;
    }
    let rows: Vec<HeatRow> = depth
        .ladder
        .rows
        .iter()
        .filter_map(|row| {
            let price = row.price.as_f64();
            if (row.bid > 0.0 || row.ask > 0.0) && price > 0.0 {
                Some(HeatRow {
                    price,
                    bid: row.bid,
                    ask: row.ask,
                })
            } else {
                None
            }
        })
        .collect();
    if rows.is_empty() {
        return;
    }
    state.last_sample_ms = now;
    state.heat.push_back(HeatFrame { ts_ms: now, rows });
    let max_columns = period.buckets.len().max(1);
    while state.heat.len() > max_columns {
        state.heat.pop_front();
    }
    while state
        .heat
        .front()
        .is_some_and(|frame| frame.ts_ms < period.open_ms)
    {
        state.heat.pop_front();
    }
}

fn chart(
    ui: &mut Ui,
    state: &mut State,
    snapshot: &Snapshot,
    depth: &DepthSnapshot,
    error: Option<&str>,
) {
    let now = now_ms();
    sample_heat(state, snapshot, depth, now);
    let (rect, _response) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BG);
    let period = &snapshot.period;
    let flow = &snapshot.flow;
    if period.end_ms <= period.open_ms {
        return;
    }
    let total_seconds = ((period.end_ms - period.open_ms) / 1000).max(1) as f64;

    // 实时叠加：快照之后的新成交来自内置 L2/逐笔 WebSocket，每秒都在更新价格线与 CVD。
    let mut buckets = period.buckets.clone();
    let mut cvd = period.cvd.clone();
    let mut live_close = period.close;
    let mut live_high = period.high;
    let mut live_low = period.low;
    let mut last_price = period.close;
    let columns = buckets.len().max(1);
    for trade in depth.tape.trades.iter().rev() {
        if trade.time_ms <= snapshot.fetched_ms
            || trade.time_ms < period.open_ms
            || trade.time_ms >= period.end_ms
        {
            continue;
        }
        let price = trade.price.as_f64();
        if price <= 0.0 {
            continue;
        }
        let index = (((trade.time_ms - period.open_ms) as f64
            / (period.end_ms - period.open_ms) as f64)
            .clamp(0.0, 0.999_999)
            * columns as f64) as usize;
        let notional = price * trade.size;
        buckets[index].price = Some(price);
        if matches!(trade.taker, Taker::Buy) {
            buckets[index].buy += notional;
        } else {
            buckets[index].sell += notional;
        }
        last_price = price;
        live_high = live_high.max(price);
        live_low = if live_low > 0.0 { live_low.min(price) } else { price };
    }
    let mut running = 0.0;
    for (index, bucket) in buckets.iter_mut().enumerate() {
        bucket.delta = bucket.buy - bucket.sell;
        running += bucket.delta;
        cvd[index] = running;
    }
    if live_low <= 0.0 {
        live_low = live_high;
    }
    live_close = last_price;
    let content_right = rect.right() - PRICE_AXIS;
    let plot_right = content_right - PROFILE_WIDTH - PROFILE_GAP;
    let plot_left = rect.left() + LEFT_GUTTER;
    if plot_right - plot_left < 160.0 {
        return;
    }
    let time_bottom = rect.bottom() - TIME_AXIS;
    let cvd_rect = Rect::from_min_max(
        pos2(plot_left, time_bottom - CVD_HEIGHT),
        pos2(plot_right, time_bottom),
    );
    let plot = Rect::from_min_max(
        pos2(plot_left, rect.top() + TOP_RESERVE),
        pos2(plot_right, cvd_rect.top() - 8.0),
    );
    if plot.height() < 100.0 {
        return;
    }
    let profile_rect = Rect::from_min_max(
        pos2(plot_right + PROFILE_GAP, plot.top()),
        pos2(content_right, plot.bottom()),
    );
    let axis_x = content_right + 8.0;

    // 价格范围：只用当前这一根 K 线内的价格
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for value in [period.open, live_high, live_low, live_close] {
        if value > 0.0 {
            low = low.min(value);
            high = high.max(value);
        }
    }
    for bucket in &buckets {
        if let Some(price) = bucket.price {
            low = low.min(price);
            high = high.max(price);
        }
    }
    if let Some(poc) = period.poc {
        low = low.min(poc);
        high = high.max(poc);
    }
    if !low.is_finite() || !high.is_finite() || !(high > low) {
        let close = if period.close > 0.0 { period.close } else { snapshot.spot };
        low = close * 0.999;
        high = close * 1.001;
    }
    let padding = (high - low) * 0.07;
    low -= padding;
    high += padding;
    let y_of = |price: f64| -> f32 {
        plot.bottom() - ((price - low) / (high - low)) as f32 * plot.height()
    };
    let x_of = |ms: i64| -> f32 {
        let fraction = ((ms - period.open_ms) as f64 / (period.end_ms - period.open_ms) as f64)
            .clamp(0.0, 1.0);
        plot.left() + fraction as f32 * plot.width()
    };
    let bucket_x = |index: usize| -> f32 {
        let columns = period.buckets.len().max(1);
        let ms = period.open_ms
            + ((index as f64 + 0.5) / columns as f64 * (period.end_ms - period.open_ms) as f64)
                as i64;
        x_of(ms)
    };

    painter.rect_filled(profile_rect, 0.0, Color32::from_rgba_unmultiplied(14, 19, 29, 255));
    painter.rect_stroke(
        profile_rect,
        0.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        egui::StrokeKind::Inside,
    );

    // 网格 / 价格轴
    let grid = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    for tick in 0..=5 {
        let price = low + (high - low) * tick as f64 / 5.0;
        let y = y_of(price);
        painter.line_segment(
            [pos2(plot.left(), y), pos2(content_right, y)],
            Stroke::new(1.0, grid),
        );
        painter.text(
            pos2(axis_x, y),
            Align2::LEFT_CENTER,
            fmt_price(price),
            FontId::proportional(10.5),
            theme::text_secondary(),
        );
    }

    // 1 秒网格
    let grid_step = (columns / 6).max(1);
    for index in (0..columns).step_by(grid_step) {
        let x = bucket_x(index);
        painter.line_segment([pos2(x, plot.top()), pos2(x, time_bottom)], Stroke::new(1.0, grid));
        let ms = period.open_ms
            + ((index as f64 + 0.5) / columns as f64 * (period.end_ms - period.open_ms) as f64)
                as i64;
        painter.text(
            pos2(x, time_bottom + 6.0),
            Align2::CENTER_TOP,
            clock_hms(ms),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    painter.line_segment(
        [pos2(content_right, plot.top()), pos2(content_right, time_bottom)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );

    // 逐笔成交热力图底图：每秒一列 × 48 个价格档，绿=主动买、红=主动卖
    let max_cell = period
        .heat
        .iter()
        .flat_map(|column| column.iter())
        .map(|(buy, sell)| buy.max(*sell))
        .fold(0.0_f64, f64::max);
    if max_cell > 0.0 && period.heat_high > period.heat_low {
        let columns_count = period.heat.len().max(1);
        let column_width = plot.width() / columns_count as f32;
        let bins = period.heat.first().map_or(0, Vec::len).max(1);
        let bin_height = (plot.height() / bins as f32).max(1.0);
        for (column_index, column) in period.heat.iter().enumerate() {
            let x = plot.left() + column_index as f32 / columns_count as f32 * plot.width();
            for (bin_index, (buy, sell)) in column.iter().enumerate() {
                let total = buy.max(*sell);
                if total <= 0.0 {
                    continue;
                }
                let price = period.heat_low
                    + (period.heat_high - period.heat_low) * (bin_index as f64 + 0.5) / bins as f64;
                let y = y_of(price);
                if y < plot.top() - bin_height || y > plot.bottom() + bin_height {
                    continue;
                }
                let alpha = ((total / max_cell).powf(0.22) * 165.0 + 45.0).min(215.0) as u8;
                let color = if buy >= sell {
                    Color32::from_rgba_unmultiplied(72, 205, 142, alpha)
                } else {
                    Color32::from_rgba_unmultiplied(235, 96, 82, alpha)
                };
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(x, y - bin_height / 2.0),
                        vec2(column_width.max(1.0), bin_height.max(1.0)),
                    ),
                    0.0,
                    color,
                );
            }
        }
    }

    // 实时 L2 盘口热力图覆盖层：每秒一列，绿=买盘挂单、红=卖盘挂单
    let max_heat = state
        .heat
        .iter()
        .flat_map(|frame| frame.rows.iter())
        .map(|row| row.bid.max(row.ask))
        .fold(0.0_f64, f64::max);
    if max_heat > 0.0 {
        let column_width = (plot.width() / columns as f32).max(1.0);
        for frame in &state.heat {
            if frame.ts_ms < period.open_ms || frame.ts_ms > period.end_ms {
                continue;
            }
            let x = x_of(frame.ts_ms);
            for row in &frame.rows {
                let size = row.bid.max(row.ask);
                if size <= 0.0 {
                    continue;
                }
                let y = y_of(row.price);
                if y < plot.top() || y > plot.bottom() {
                    continue;
                }
                let alpha = ((size / max_heat).sqrt() * 135.0 + 8.0) as u8;
                let color = if row.bid >= row.ask {
                    Color32::from_rgba_unmultiplied(75, 205, 140, alpha)
                } else {
                    Color32::from_rgba_unmultiplied(242, 104, 88, alpha)
                };
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(x - column_width / 2.0, y - 1.4),
                        vec2(column_width, 2.8),
                    ),
                    0.0,
                    color,
                );
            }
        }
    }

    // 当前这一根 K 线（画在当前时刻位置）
    if period.open > 0.0 && period.high >= period.low {
        let x = x_of(now.min(period.end_ms).max(period.open_ms));
        let body_width = 12.0;
        let color = if live_close >= period.open {
            theme::up()
        } else {
            theme::down()
        };
        painter.line_segment(
            [
                pos2(x, y_of(live_high)),
                pos2(x, y_of(live_low)),
            ],
            Stroke::new(1.3, color),
        );
        let y_open = y_of(period.open);
        let y_close = y_of(live_close);
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x - body_width / 2.0, y_open.min(y_close)),
                pos2(x + body_width / 2.0, y_open.max(y_close).max(y_open.min(y_close) + 1.0)),
            ),
            0.0,
            color,
        );
    }

    // 价格线（每秒最后成交价）
    let mut line: Vec<Pos2> = Vec::new();
    for (index, bucket) in buckets.iter().enumerate() {
        let Some(price) = bucket.price else {
            continue;
        };
        let y = y_of(price);
        line.push(pos2(bucket_x(index), y.clamp(plot.top(), plot.bottom())));
    }
    if line.len() > 1 {
        painter.add(egui::Shape::line(
            line.clone(),
            Stroke::new(1.6, Color32::from_rgb(235, 238, 245)),
        ));
    }

    // 大单气泡
    let mut bubble_hits: Vec<(Pos2, f32, &LargeTrade)> = Vec::new();
    for trade in &period.bubbles {
        if trade.time_ms < period.open_ms || trade.time_ms > period.end_ms {
            continue;
        }
        if trade.price < low || trade.price > high {
            continue;
        }
        let x = x_of(trade.time_ms);
        let y = y_of(trade.price);
        let color = if trade.buy {
            Color32::from_rgb(90, 225, 140)
        } else {
            Color32::from_rgb(255, 108, 92)
        };
        let scale = (trade.notional / period.bubble_threshold.max(1.0)).sqrt();
        let radius = (scale * 3.0).clamp(2.5, 10.0) as f32;
        painter.circle_filled(pos2(x, y), radius, with_alpha(color, 105));
        painter.circle_stroke(pos2(x, y), radius, Stroke::new(1.2, color));
        bubble_hits.push((pos2(x, y), radius, trade));
    }

    // 最大挂单墙（来自实时 L2）
    let mut top_ask: Option<(f64, f64)> = None;
    let mut top_bid: Option<(f64, f64)> = None;
    for row in &depth.ladder.rows {
        let price = row.price.as_f64();
        if price <= 0.0 {
            continue;
        }
        if row.ask > 0.0 {
            let notional = price * row.ask;
            if top_ask.is_none_or(|best| notional > best.1) {
                top_ask = Some((price, notional));
            }
        }
        if row.bid > 0.0 {
            let notional = price * row.bid;
            if top_bid.is_none_or(|best| notional > best.1) {
                top_bid = Some((price, notional));
            }
        }
    }
    let mut max_wall = 0.0_f64;
    for (wall, ask) in [(top_ask, true), (top_bid, false)] {
        let Some((price, notional)) = wall else { continue };
        if price < low || price > high {
            continue;
        }
        max_wall = max_wall.max(notional);
        let y = y_of(price);
        let color = if ask {
            Color32::from_rgb(255, 120, 105)
        } else {
            Color32::from_rgb(95, 220, 150)
        };
        dashed_segment(
            &painter,
            pos2(plot.left(), y),
            pos2(plot.right(), y),
            with_alpha(color, 160),
            1.0,
        );
        let text = format!("{} {}", if ask { "卖" } else { "买" }, fmt_usd(notional));
        let pill = Rect::from_min_size(pos2(plot.left() + 4.0, y - 9.0), vec2(74.0, 17.0));
        painter.rect_filled(pill, 3.0, with_alpha(color, 90));
        painter.text(
            pill.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(10.0),
            Color32::from_white_alpha(235),
        );
    }

    // 右侧 VPVR 分布（按当前这根 K 线的逐笔成交）
    painter.text(
        profile_rect.left_top() + vec2(6.0, 5.0),
        Align2::LEFT_TOP,
        "VPVR / 深度",
        FontId::proportional(10.5),
        theme::text_secondary(),
    );
    let max_profile = period
        .profile
        .iter()
        .map(|(_, value)| *value)
        .fold(0.0_f64, f64::max);
    if max_profile > 0.0 {
        for (price, value) in &period.profile {
            if *value <= 0.0 {
                continue;
            }
            let y = y_of(*price);
            if y < plot.top() + 20.0 || y > plot.bottom() {
                continue;
            }
            let length = (*value / max_profile) as f32 * (PROFILE_WIDTH - 12.0);
            let color = if period.poc.is_some_and(|poc| (*price - poc).abs() < 1e-9) {
                Color32::from_rgb(236, 173, 88)
            } else if *price >= period.close {
                Color32::from_rgb(226, 125, 88)
            } else {
                Color32::from_rgb(72, 190, 160)
            };
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(profile_rect.right() - 2.0 - length, y - 3.0),
                    pos2(profile_rect.right() - 2.0, y + 3.0),
                ),
                0.0,
                with_alpha(color, 200),
            );
        }
    }

    // POC 线
    if let Some(poc) = period.poc
        && poc >= low
        && poc <= high
    {
        let y = y_of(poc);
        dashed_segment(
            &painter,
            pos2(plot.left(), y),
            pos2(plot.right(), y),
            Color32::from_rgb(236, 173, 88),
            1.2,
        );
        painter.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("POC {}", fmt_price(poc)),
            FontId::proportional(9.5),
            Color32::from_rgb(236, 173, 88),
        );
    }

    // 当前价标签
    if last_price > 0.0 {
        let y = y_of(last_price).clamp(plot.top(), plot.bottom());
        let tag = Rect::from_min_size(pos2(content_right + 2.0, y - 9.0), vec2(70.0, 18.0));
        painter.rect_filled(tag, 3.0, Color32::from_rgb(235, 235, 235));
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            fmt_price(last_price),
            FontId::proportional(10.5),
            Color32::from_rgb(15, 18, 24),
        );
        dashed_segment(
            &painter,
            pos2(plot.left(), y),
            pos2(content_right, y),
            Color32::from_white_alpha(80),
            1.0,
        );
    }

    // 底部 CVD / 每列 Delta
    draw_cvd(
        &painter,
        cvd_rect,
        period,
        &buckets,
        &cvd,
        flow,
        &bucket_x,
        total_seconds,
    );

    // 顶部说明
    let bubble_threshold = period.bubble_threshold;
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        format!(
            "{} · {} 当前一根K线 · 开 {} 高 {} 低 {} 现 {} · 更新 {}",
            state.symbol,
            state.timeframe.label(),
            fmt_price(period.open),
            fmt_price(live_high),
            fmt_price(live_low),
            fmt_price(live_close),
            clock_hms(now)
        ),
        FontId::proportional(11.5),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 20.0),
        Align2::LEFT_TOP,
        format!(
            "1s 网格 · 气泡 ≥ {} · 最大挂单 ≥ {} · POC {} · 周期 {}s",
            fmt_usd(bubble_threshold),
            if max_wall > 0.0 { fmt_usd(max_wall) } else { "—".to_owned() },
            period.poc.map_or("—".to_owned(), fmt_price),
            period.end_ms.saturating_sub(period.open_ms) / 1000
        ),
        FontId::proportional(10.0),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 34.0),
        Align2::LEFT_TOP,
        "热力图：底=逐笔成交（绿买/红卖），亮条=实时 L2 挂单深度（每秒采样，窗口内累积）",
        FontId::proportional(10.0),
        theme::text_tertiary(),
    );
    if let Some(error) = error {
        painter.text(
            pos2(rect.left() + 12.0, rect.bottom() - 4.0),
            Align2::LEFT_BOTTOM,
            format!("刷新失败，显示上次数据：{error}"),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    } else {
        painter.text(
            pos2(plot.left(), rect.bottom() - 4.0),
            Align2::LEFT_BOTTOM,
            format!(
                "当前K线剩余 {} · CVD {} · 现货 {}",
                countdown(now, period.end_ms),
                fmt_signed_usd(cvd.last().copied().unwrap_or(0.0)),
                fmt_price(snapshot.spot)
            ),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    if let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) {
        let hit = bubble_hits
            .iter()
            .filter(|(center, radius, _)| center.distance(pointer) <= radius + 3.0)
            .min_by(|a, b| {
                a.0.distance(pointer)
                    .partial_cmp(&b.0.distance(pointer))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some((_, _, trade)) = hit {
            let lines = [
                format!("方向  {}", if trade.buy { "主动买" } else { "主动卖" }),
                format!("时间  {}", clock_hms(trade.time_ms)),
                format!("价格  {}", fmt_price(trade.price)),
                format!("数量  {:.4}", trade.qty),
                format!("金额  {}", fmt_usd(trade.notional)),
            ];
            let width = 158.0;
            let height = 12.0 + lines.len() as f32 * 15.0;
            let mut origin = pointer + vec2(14.0, 14.0);
            if origin.x + width > rect.right() {
                origin.x = pointer.x - width - 14.0;
            }
            if origin.y + height > rect.bottom() {
                origin.y = pointer.y - height - 14.0;
            }
            let box_rect = Rect::from_min_size(origin, vec2(width, height));
            painter.rect_filled(box_rect, 4.0, Color32::from_rgba_unmultiplied(18, 24, 34, 242));
            painter.rect_stroke(
                box_rect,
                4.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                egui::StrokeKind::Inside,
            );
            for (index, line) in lines.iter().enumerate() {
                painter.text(
                    pos2(box_rect.left() + 8.0, box_rect.top() + 7.0 + index as f32 * 15.0),
                    Align2::LEFT_TOP,
                    line,
                    FontId::proportional(10.5),
                    theme::text_primary(),
                );
            }
        }
    }
}


fn draw_cvd(
    painter: &Painter,
    rect: Rect,
    period: &orderflow::PeriodFlow,
    buckets: &[orderflow::PeriodBucket],
    cvd: &[f64],
    flow: &OrderFlow,
    bucket_x: &impl Fn(usize) -> f32,
    _total_seconds: f64,
) {
    painter.line_segment(
        [pos2(rect.left(), rect.top()), pos2(rect.right(), rect.top())],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );
    let cvd_now = cvd.last().copied().unwrap_or(0.0);
    painter.text(
        pos2(rect.left() + 6.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        format!(
            "CVD {}  截至 {} · 柱: 每列 Delta",
            fmt_signed_usd(cvd_now),
            clock_hms(now_ms())
        ),
        FontId::proportional(10.0),
        theme::text_secondary(),
    );
    let _ = flow;
    let max_delta = buckets
        .iter()
        .map(|bucket| bucket.delta.abs())
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let zero_y = rect.center().y + 8.0;
    let half = (rect.bottom() - 4.0 - zero_y).max(4.0);
    painter.line_segment(
        [pos2(rect.left(), zero_y), pos2(rect.right(), zero_y)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );
    let bar_width = (rect.width() / buckets.len().max(1) as f32 * 0.7).clamp(1.0, 8.0);
    for (index, bucket) in buckets.iter().enumerate() {
        let height = (bucket.delta.abs() / max_delta) as f32 * (half - 4.0);
        if height < 0.5 {
            continue;
        }
        let x = bucket_x(index);
        let color = if bucket.delta >= 0.0 {
            with_alpha(theme::up(), 190)
        } else {
            with_alpha(theme::down(), 190)
        };
        let (top, bottom) = if bucket.delta >= 0.0 {
            (zero_y - height, zero_y)
        } else {
            (zero_y, zero_y + height)
        };
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x - bar_width / 2.0, top),
                pos2(x + bar_width / 2.0, bottom),
            ),
            0.0,
            color,
        );
    }
    let (low, high) = cvd.iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(low, high), value| (low.min(*value), high.max(*value)),
    );
    let span = (high - low).max(1.0);
    let points: Vec<Pos2> = cvd
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let y = rect.top() + 20.0 + ((high - value) / span) as f32 * (rect.height() - 28.0);
            pos2(bucket_x(index), y.clamp(rect.top() + 18.0, rect.bottom() - 4.0))
        })
        .collect();
    if points.len() > 1 {
        painter.add(egui::Shape::line(
            points,
            Stroke::new(1.6, Color32::from_rgb(90, 160, 255)),
        ));
    }
    painter.text(
        pos2(rect.right() - 4.0, rect.top() + 4.0),
        Align2::RIGHT_TOP,
        format!("{} / {}", fmt_signed_usd(high), fmt_signed_usd(low)),
        FontId::proportional(9.5),
        theme::text_tertiary(),
    );
}

fn side_panel(
    ui: &mut Ui,
    state: &mut State,
    snapshot: &Snapshot,
    depth: &DepthSnapshot,
    market: &DepthMarket,
    error: Option<&str>,
) {
    let flow = &snapshot.flow;
    let period = &snapshot.period;
    heading(ui, "订单流");
    section(ui, |ui| {
        value_row(ui, "5m 主动买", &fmt_usd(flow.flow_5m_buy), theme::up());
        value_row(ui, "5m 主动卖", &fmt_usd(flow.flow_5m_sell), theme::down());
        let delta = flow.flow_5m_buy - flow.flow_5m_sell;
        value_row(
            ui,
            "5m Delta",
            &fmt_signed_usd(delta),
            if delta >= 0.0 { theme::up() } else { theme::down() },
        );
        value_row(
            ui,
            "成交速度",
            &format!(
                "{:.1}/s · 均 {} · 最大 {}",
                flow.trades_per_sec,
                fmt_usd(flow.avg_trade),
                fmt_usd(flow.max_trade)
            ),
            theme::text_primary(),
        );
        let (large_buy, large_sell) =
            period.large_trades.iter().fold((0.0, 0.0), |acc, trade| {
                if trade.buy {
                    (acc.0 + trade.notional, acc.1)
                } else {
                    (acc.0, acc.1 + trade.notional)
                }
            });
        value_row(
            ui,
            "大单净流",
            &format!(
                "{} (买 {} / 卖 {})",
                fmt_signed_usd(large_buy - large_sell),
                fmt_usd(large_buy),
                fmt_usd(large_sell)
            ),
            if large_buy >= large_sell { theme::up() } else { theme::down() },
        );
        if let (Some(high), Some(low)) = (flow.high24, flow.low24) {
            value_row(
                ui,
                "24h 高 / 低",
                &format!("{} / {}", fmt_price(high), fmt_price(low)),
                theme::text_primary(),
            );
        }
        if let Some(open_interest) = flow.open_interest {
            value_row(
                ui,
                "持仓量 OI",
                &format!("{:.0} {}", open_interest, base_asset(&state.symbol)),
                theme::text_primary(),
            );
        }
        if let Some(rate) = flow.funding_rate {
            value_row(
                ui,
                "资金费率",
                &format!("{:+.4}%", rate * 100.0),
                theme::text_primary(),
            );
        }
    });

    ui.add_space(6.0);
    heading(ui, "实时订单簿 + 逐笔成交");
    let book_height = (ui.available_height() - 160.0).clamp(220.0, 520.0);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), book_height),
        Layout::top_down(Align::Min),
        |ui| {
            let feed = BookFeed {
                venue: market.venue,
                symbol: &market.symbol,
                quote: market.quote.as_deref(),
                snapshot: depth,
            };
            market_flow::show_book(
                ui,
                &mut state.market_flow.book,
                &BookBody { feed: Some(feed) },
            );
        },
    );

    ui.add_space(6.0);
    heading(ui, "大单扫盘 ≥ $100K");
    egui::ScrollArea::vertical()
        .id_salt("orderflow-large-sweeps")
        .max_height(130.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            section(ui, |ui| {
                if period.large_trades.is_empty() {
                    ui.label(kit::text(
                        "当前这根 K 线里还没有 ≥ $100K 的大单",
                        kit::size::CAPTION,
                        kit::REGULAR,
                        theme::text_tertiary(),
                    ));
                } else {
                    for trade in period.large_trades.iter().take(30) {
                        large_trade_row(ui, trade);
                    }
                }
            });
        });
    if let Some(error) = error {
        ui.add_space(6.0);
        ui.label(kit::text(
            format!("刷新失败，显示上次数据：{error}"),
            kit::size::CAPTION,
            kit::REGULAR,
            theme::text_tertiary(),
        ));
    }
}

fn base_asset(symbol: &str) -> &str {
    symbol
        .strip_suffix("USDT")
        .or_else(|| symbol.strip_suffix("USDC"))
        .unwrap_or(symbol)
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(kit::text(
        text,
        kit::size::HEADLINE,
        kit::SEMIBOLD,
        theme::text_primary(),
    ));
    ui.add_space(4.0);
}

fn section(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    kit::card_frame(false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

fn value_row(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(kit::text(
            label,
            kit::size::CAPTION,
            kit::REGULAR,
            theme::text_secondary(),
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(kit::text(value, kit::size::CALLOUT, kit::SEMIBOLD, color));
        });
    });
}

fn large_trade_row(ui: &mut Ui, trade: &LargeTrade) {
    let color = if trade.buy { theme::up() } else { theme::down() };
    ui.horizontal(|ui| {
        ui.label(kit::text(
            clock_label(trade.time_ms),
            kit::size::CAPTION,
            kit::REGULAR,
            theme::text_tertiary(),
        ));
        ui.label(kit::text(
            fmt_price(trade.price),
            kit::size::CAPTION,
            kit::REGULAR,
            theme::text_secondary(),
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(kit::text(
                format!(
                    "{} {}",
                    if trade.buy { "B" } else { "S" },
                    fmt_usd(trade.notional)
                ),
                kit::size::CAPTION,
                kit::SEMIBOLD,
                color,
            ));
        });
    });
}

fn dashed_segment(painter: &Painter, from: Pos2, to: Pos2, color: Color32, width: f32) {
    let dash = 6.0;
    let gap = 5.0;
    let mut x = from.x;
    while x < to.x {
        let next = (x + dash).min(to.x);
        painter.line_segment(
            [pos2(x, from.y), pos2(next, to.y)],
            Stroke::new(width, color),
        );
        x += dash + gap;
    }
}

fn clock_hms(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|at| at.strftime("%H:%M:%S").to_string())
        .unwrap_or_default()
}

fn clock_label(ms: i64) -> String {
    clock_hms(ms)
}

fn countdown(now: i64, end: i64) -> String {
    let remaining = ((end - now).max(0) / 1000) as u64;
    format!("{:02}:{:02}", remaining / 60, remaining % 60)
}

fn fmt_price(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        return "—".to_owned();
    }
    if value >= 1000.0 {
        thousands(value.round() as i64)
    } else if value >= 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.4}")
    }
}

fn thousands(value: i64) -> String {
    let digits: Vec<char> = value.abs().to_string().chars().collect();
    let mut out = String::new();
    for (index, digit) in digits.iter().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(*digit);
    }
    if value < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn fmt_usd(value: f64) -> String {
    let magnitude = value.abs();
    let body = if magnitude >= 1_000_000_000.0 {
        format!("{:.2}B", magnitude / 1_000_000_000.0)
    } else if magnitude >= 1_000_000.0 {
        format!("{:.2}M", magnitude / 1_000_000.0)
    } else if magnitude >= 1_000.0 {
        format!("{:.1}K", magnitude / 1_000.0)
    } else {
        format!("{magnitude:.0}")
    };
    if value < 0.0 {
        format!("-${body}")
    } else {
        format!("${body}")
    }
}

fn fmt_signed_usd(value: f64) -> String {
    if value < 0.0 {
        fmt_usd(value)
    } else {
        format!("+{}", fmt_usd(value))
    }
}

fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
