//! 独立的「订单流」窗口：当前周期的滚动 K 线固定在右侧，右缘直接叠加实时订单簿；
//! 1 秒网格逐笔热力 + 实时 L2 挂单深度、气泡、CVD，不显示 VPVR 深度栏和订单流摘要卡。

use crate::clock::now_ms;
use crate::host::depth::DepthHost;
use crate::service::notify::Notify;
use crate::service::options::Timeframe;
use crate::service::orderflow::{self, LargeTrade, OrderFlow, Snapshot};
use crate::ui::market_flow::{self, BookBody, BookFeed, BookViewState};
use crate::ui::icons::Icon;
use crate::ui::{kit, theme};
use degenview_market_core::depth::{DepthMarket, DepthSnapshot, Link, View as DepthView};
use degenview_market_core::exchange::{Exchange, ExchangeMarket, Market};
use degenview_market_core::lock::lock;
use degenview_market_core::taker_flow::Taker;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke, Ui,
    pos2, vec2,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const LEFT_GUTTER: f32 = 28.0;
const RIGHT_AXIS: f32 = 66.0;
const DEPTH_LANE: f32 = 160.0;
const TIME_AXIS: f32 = 24.0;
const TOP_RESERVE: f32 = 46.0;
const CVD_HEIGHT: f32 = 104.0;
const BG: Color32 = Color32::from_rgb(10, 13, 19);
const BOOK_BG: Color32 = Color32::from_rgb(12, 16, 24);

struct HeatRow {
    price: f64,
    bid: f64,
    ask: f64,
}

struct HeatFrame {
    ts_ms: i64,
    rows: Vec<HeatRow>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum RangeMode {
    Auto,
    P01,
    P025,
    P05,
    P1,
    #[default]
    Fit,
}

impl RangeMode {
    fn percent(self) -> Option<f64> {
        match self {
            Self::P01 => Some(0.001),
            Self::P025 => Some(0.0025),
            Self::P05 => Some(0.005),
            Self::P1 => Some(0.01),
            Self::Auto | Self::Fit => None,
        }
    }
}

struct State {
    symbol: String,
    symbol_query: String,
    timeframe: Timeframe,
    range_mode: RangeMode,
    book: BookViewState,
    heat: VecDeque<HeatFrame>,
    last_sample_ms: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            symbol: "BTCUSDT.P".to_owned(),
            symbol_query: String::new(),
            timeframe: Timeframe::M5,
            range_mode: RangeMode::Fit,
            book: BookViewState::default(),
            heat: VecDeque::new(),
            last_sample_ms: 0,
        }
    }
}

static OPEN: AtomicBool = AtomicBool::new(false);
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
            .with_min_inner_size([1000.0, 560.0]),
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
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    let notify = Notify::from(ui.ctx());
    let view = orderflow::view(&state.symbol, state.timeframe, now_ms(), &notify);

    egui::Panel::top("orderflow-top")
        .exact_size(78.0)
        .frame(
            egui::Frame::new()
                .fill(BG)
                .inner_margin(egui::Margin::ZERO),
        )
        .show(ui, |ui| header(ui, &mut state));
    if let Some(snapshot) = view.snapshot.as_deref() {
        let native = state.symbol.strip_suffix(".P").unwrap_or(&state.symbol);
        let market = DepthMarket {
            venue: ExchangeMarket::new(Exchange::Binance, Market::Perpetual),
            symbol: native.to_owned(),
            quote: Some("USDT".to_owned()),
        };
        state.book.follow(Some(&market));
        let book_depth = depth_host.watch(ui.ctx(), &market, state.book.view());
        // 盘口热力/右侧深度用独立细粒度视图：不受订单簿聚合档位影响，只按价格范围裁剪。
        let tick = book_depth.tick;
        let chart_depth = depth_host.watch(
            ui.ctx(),
            &market,
            DepthView {
                group: (tick.as_f64() > 0.0).then(|| tick.times(10)),
                centre: None,
                rows: 1200,
            },
        );
        egui::Panel::right("orderflow-orderbook")
            .resizable(true)
            .default_size(380.0)
            .min_size(300.0)
            .max_size(500.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(12, 15, 22))
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| {
                ui.label(kit::text(
                    "订单簿",
                    kit::size::HEADLINE,
                    kit::SEMIBOLD,
                    theme::text_primary(),
                ));
                ui.add_space(6.0);
                let feed = BookFeed {
                    venue: market.venue,
                    symbol: &market.symbol,
                    quote: market.quote.as_deref(),
                    snapshot: &book_depth,
                };
                market_flow::show_book(ui, &mut state.book, &BookBody { feed: Some(feed) });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| {
                chart(ui, &mut state, snapshot, &chart_depth, view.error.as_deref());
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

fn searchable_symbol_picker(
    ui: &mut Ui,
    width: f32,
    labels: &[String],
    selected: usize,
    query: &mut String,
) -> Option<usize> {
    let current = labels.get(selected).map(String::as_str);
    let response = kit::picker_trigger(ui, width, 34.0, current, "", true);
    let popup_id = egui::Popup::default_response_id(&response);
    let was_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    if !was_open {
        query.clear();
    }
    let mut chosen = None;
    let popup = egui::Popup::menu(&response)
        .frame(kit::menu_frame())
        .width(240.0)
        .gap(4.0);
    kit::show_popup(&response, popup, |ui| {
        ui.set_min_width(220.0);
        let event = kit::search_box::compact_search_box(
            ui,
            Icon::Magnifier,
            query,
            false,
            "搜索合约…",
            ui.make_persistent_id("orderflow-symbol-search"),
            !was_open,
        );
        let needle = query.trim().to_lowercase();
        let filtered: Vec<usize> = labels
            .iter()
            .enumerate()
            .filter(|(_, label)| needle.is_empty() || label.to_lowercase().contains(&needle))
            .map(|(index, _)| index)
            .collect();
        if event.submitted || event.changed {
            if event.submitted && !filtered.is_empty() {
                chosen = Some(filtered[0]);
                ui.close();
            }
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("orderflow-symbol-search-list")
            .max_height(260.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if filtered.is_empty() {
                    ui.label(kit::text(
                        "没有匹配合约",
                        kit::size::CAPTION,
                        kit::REGULAR,
                        theme::text_tertiary(),
                    ));
                }
                for index in filtered {
                    let clicked = kit::menu_item_marked(
                        ui,
                        Icon::Check,
                        &labels[index],
                        index == selected,
                    );
                    if clicked {
                        chosen = Some(index);
                        ui.close();
                    }
                }
            });
    });
    chosen
}

fn header(ui: &mut Ui, state: &mut State) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, 76.0),
        Layout::top_down(Align::Min),
        |ui| {
            ui.allocate_ui_with_layout(
                vec2(width, 38.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add_space(14.0);
                    ui.label(kit::text(
                        "订单流",
                        16.0,
                        kit::SEMIBOLD,
                        theme::text_primary(),
                    ));
                    ui.add_space(14.0);
                    let mut symbols = orderflow::symbols(&Notify::from(ui.ctx()));
                    if symbols.is_empty() {
                        symbols = ["BTCUSDT.P", "ETHUSDT.P", "SOLUSDT.P"]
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
                    if let Some(picked) =
                        searchable_symbol_picker(ui, 150.0, &symbols, selected, &mut state.symbol_query)
                        && symbols[picked] != state.symbol
                    {
                        state.symbol = symbols[picked].clone();
                        state.heat.clear();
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
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(14.0);
                        ui.label(kit::text(
                            "实时 1s · K线固定右侧中间 · Binance 永续 L2/逐笔",
                            kit::size::CAPTION,
                            kit::REGULAR,
                            theme::text_tertiary(),
                        ));
                    });
                },
            );
            ui.allocate_ui_with_layout(
                vec2(width, 38.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add_space(14.0);
                    ui.label(kit::text(
                        "价格范围",
                        kit::size::CAPTION,
                        kit::REGULAR,
                        theme::text_tertiary(),
                    ));
                    let mut mode = state.range_mode;
                    use RangeMode::{Auto, Fit, P01, P025, P05, P1};
                    kit::segmented(
                        ui,
                        ui.make_persistent_id("orderflow-range"),
                        &[
                            (Auto, "自动"),
                            (P01, "±0.1%"),
                            (P025, "±0.25%"),
                            (P05, "±0.5%"),
                            (P1, "±1%"),
                            (Fit, "适应"),
                        ],
                        &mut mode,
                    );
                    if mode != state.range_mode {
                        state.range_mode = mode;
                    }
                },
            );
        },
    );
}

fn sample_heat(state: &mut State, depth: &DepthSnapshot, now: i64) {
    let period_ms = state.timeframe.seconds() * 1000;
    let window_start = now - period_ms;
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
    while state
        .heat
        .front()
        .is_some_and(|frame| frame.ts_ms < window_start)
    {
        state.heat.pop_front();
    }
    while state.heat.len() > 900 {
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
    sample_heat(state, depth, now);
    let (rect, _response) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BG);
    let period = &snapshot.period;
    let flow = &snapshot.flow;
    let period_ms = (period.end_ms - period.open_ms).max(1);
    let window_start = now - period_ms;
    let window_len = period_ms as f64;

    // 滚动窗口右端钉在 now：快照窗口 end 之后的新成交来自内置 L2/逐笔 WebSocket。
    let mut live: Vec<(i64, f64, f64, bool)> = depth
        .tape
        .trades
        .iter()
        .filter(|trade| {
            trade.time_ms >= period.end_ms
                && trade.time_ms >= window_start
                && trade.time_ms <= now
        })
        .filter_map(|trade| {
            let price = trade.price.as_f64();
            if price > 0.0 {
                Some((
                    trade.time_ms,
                    price,
                    price * trade.size,
                    matches!(trade.taker, Taker::Buy),
                ))
            } else {
                None
            }
        })
        .collect();
    live.sort_by_key(|trade| trade.0);

    let mut live_close = period.close;
    let mut live_high = period.high;
    let mut live_low = period.low;
    for (_, price, _, _) in &live {
        live_close = *price;
        live_high = if live_high > 0.0 { live_high.max(*price) } else { *price };
        live_low = if live_low > 0.0 { live_low.min(*price) } else { *price };
    }
    if live_close <= 0.0 {
        live_close = snapshot.spot;
    }
    if live_high <= 0.0 {
        live_high = live_close;
    }
    if live_low <= 0.0 {
        live_low = live_close;
    }

    let depth_right = rect.right() - RIGHT_AXIS - 4.0;
    let depth_left = depth_right - DEPTH_LANE;
    let plot_left = rect.left() + LEFT_GUTTER;
    let plot_right = depth_left - 8.0;
    if plot_right - plot_left < 200.0 {
        return;
    }
    let depth_rect = Rect::from_min_max(
        pos2(depth_left, rect.top() + TOP_RESERVE),
        pos2(depth_right, rect.bottom() - TIME_AXIS - CVD_HEIGHT - 8.0),
    );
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
    // 价格范围：当前 K 线 + 滚动窗口内价格
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for value in [period.open, live_high, live_low, live_close] {
        if value > 0.0 {
            low = low.min(value);
            high = high.max(value);
        }
    }
    let columns = period.buckets.len().max(1);
    let bucket_time = |index: usize| -> i64 {
        period.open_ms
            + ((index as f64 + 0.5) / columns as f64 * period_ms as f64) as i64
    };
    for (index, bucket) in period.buckets.iter().enumerate() {
        let ts = bucket_time(index);
        if ts < window_start || ts > now {
            continue;
        }
        if let Some(price) = bucket.price {
            low = low.min(price);
            high = high.max(price);
        }
    }
    for (_, price, _, _) in &live {
        low = low.min(*price);
        high = high.max(*price);
    }
    if let Some(poc) = period.poc {
        low = low.min(poc);
        high = high.max(poc);
    }
    if !low.is_finite() || !high.is_finite() || !(high > low) {
        let close = if live_close > 0.0 { live_close } else { snapshot.spot };
        low = close * 0.999;
        high = close * 1.001;
    }
    if low.is_finite() && high.is_finite() && high > low {
        let anchor = if live_close > 0.0 { live_close } else { (low + high) / 2.0 };
        if let Some(percent) = state.range_mode.percent() {
            let half = (anchor * percent).max(anchor * 1e-6);
            low = anchor - half;
            high = anchor + half;
        } else if state.range_mode == RangeMode::Auto {
            let padding = (high - low) * 0.07;
            low -= padding;
            high += padding;
        } else {
            let half = ((anchor - low).max(high - anchor) * 1.12).max(anchor * 1e-6);
            low = anchor - half;
            high = anchor + half;
        }
    }
    let y_of = |price: f64| -> f32 {
        plot.bottom() - ((price - low) / (high - low)) as f32 * plot.height()
    };
    let x_of = |ms: i64| -> f32 {
        let fraction = ((ms - window_start) as f64 / window_len).clamp(0.0, 1.0);
        plot.left() + fraction as f32 * plot.width()
    };

    // 网格 / 价格轴（放左侧，右边整块留给订单簿）
    let grid = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    let tick_count = ((plot.height() / 54.0).round() as usize).clamp(4, 10);
    for tick in 0..=tick_count {
        let price = low + (high - low) * tick as f64 / tick_count as f64;
        let y = y_of(price);
        painter.line_segment(
            [pos2(plot.left(), y), pos2(depth_right, y)],
            Stroke::new(1.0, grid),
        );
        painter.text(
            pos2(rect.right() - 6.0, y),
            Align2::RIGHT_CENTER,
            fmt_price(price),
            FontId::proportional(10.5),
            theme::text_secondary(),
        );
    }
    for tick in 0..=6 {
        let ms = window_start + (window_len * tick as f64 / 6.0) as i64;
        let x = x_of(ms);
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, time_bottom)],
            Stroke::new(1.0, grid),
        );
        painter.text(
            pos2(x, time_bottom + 6.0),
            Align2::CENTER_TOP,
            clock_hms(ms),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    painter.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
        egui::StrokeKind::Inside,
    );

    // 逐笔成交热力图底图：按价格档做衰减累积，整段时间都有连续的流动性带
    let bins = period.heat.first().map_or(0, Vec::len).max(1);
    if !period.heat.is_empty() && period.heat_high > period.heat_low {
        let mut decayed = vec![0.0_f64; bins];
        let mut net = vec![0.0_f64; bins];
        for column in &period.heat {
            for (bin, (buy, sell)) in column.iter().enumerate() {
                decayed[bin] += buy + sell;
                net[bin] += buy - sell;
            }
        }
        let mut smoothed: Vec<Vec<(f64, f64)>> = vec![vec![(0.0, 0.0); bins]; columns];
        let mut max_level = 0.0_f64;
        for (column_index, column) in period.heat.iter().enumerate() {
            for bin in 0..bins {
                decayed[bin] *= 0.994;
                net[bin] *= 0.994;
                let (buy, sell) = column[bin];
                decayed[bin] += buy + sell;
                net[bin] += buy - sell;
                smoothed[column_index][bin] = (decayed[bin], net[bin]);
                max_level = max_level.max(decayed[bin]);
            }
        }
        if max_level > 0.0 {
            let column_width = plot.width() / columns as f32;
            let bin_height = (plot.height() / bins as f32).max(1.0);
            for (column_index, column) in smoothed.iter().enumerate() {
                let ts = bucket_time(column_index);
                if ts < window_start || ts > now {
                    continue;
                }
                let x = x_of(ts);
                for (bin_index, (level, signed)) in column.iter().enumerate() {
                    if *level <= 0.0 {
                        continue;
                    }
                    let price = period.heat_low
                        + (period.heat_high - period.heat_low)
                            * (bin_index as f64 + 0.5)
                            / bins as f64;
                    let y = y_of(price);
                    if y < plot.top() - bin_height || y > plot.bottom() + bin_height {
                        continue;
                    }
                    let alpha = ((level / max_level).powf(0.45) * 150.0 + 8.0).min(170.0) as u8;
                    let color = if *signed >= 0.0 {
                        Color32::from_rgba_unmultiplied(62, 175, 122, alpha)
                    } else {
                        Color32::from_rgba_unmultiplied(212, 76, 66, alpha)
                    };
                    painter.rect_filled(
                        Rect::from_min_size(
                            pos2(x - column_width / 2.0, y - bin_height / 2.0),
                            vec2(column_width.max(1.0), bin_height.max(1.0)),
                        ),
                        0.0,
                        color,
                    );
                }
            }
        }
    }

    // 实时 L2 挂单深度热力覆盖层
    let max_heat = state
        .heat
        .iter()
        .flat_map(|frame| frame.rows.iter())
        .map(|row| row.bid.max(row.ask))
        .fold(0.0_f64, f64::max);
    if max_heat > 0.0 {
        let column_width = (plot.width() / columns as f32 * 2.0).max(2.0);
        for frame in &state.heat {
            if frame.ts_ms < window_start || frame.ts_ms > now {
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
                let alpha = ((size / max_heat).sqrt() * 145.0 + 12.0) as u8;
                let color = if row.bid >= row.ask {
                    Color32::from_rgba_unmultiplied(75, 215, 145, alpha)
                } else {
                    Color32::from_rgba_unmultiplied(245, 105, 88, alpha)
                };
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(x - column_width / 2.0, y - 1.5),
                        vec2(column_width, 3.0),
                    ),
                    0.0,
                    color,
                );
            }
        }
    }

    // 右侧盘口深度分布（橙=卖盘档位，青=买盘档位，价格轴在最右侧）
    draw_depth_profile(&painter, depth_rect, depth, low, high, &y_of);

    // 当前这一根 K 线：钉死在图表右边缘
    if live_close > 0.0 {
        let x = plot.right() - 10.0;
        let body_width = 12.0;
        let open = if period.open > 0.0 { period.open } else { live_close };
        let color = if live_close >= open {
            theme::up()
        } else {
            theme::down()
        };
        painter.line_segment(
            [pos2(x, y_of(live_high)), pos2(x, y_of(live_low))],
            Stroke::new(1.4, color),
        );
        let y_open = y_of(open);
        let y_close = y_of(live_close);
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x - body_width / 2.0, y_open.min(y_close)),
                pos2(
                    x + body_width / 2.0,
                    y_open.max(y_close).max(y_open.min(y_close) + 1.5),
                ),
            ),
            0.0,
            color,
        );
    }

    // 价格线（快照逐秒 + 快照之后的逐笔实时点）
    let mut line: Vec<Pos2> = Vec::new();
    for (index, bucket) in period.buckets.iter().enumerate() {
        let ts = bucket_time(index);
        if ts < window_start || ts > now {
            continue;
        }
        let Some(price) = bucket.price else {
            continue;
        };
        let y = y_of(price).clamp(plot.top(), plot.bottom());
        line.push(pos2(x_of(ts), y));
    }
    for (ts, price, _, _) in &live {
        let y = y_of(*price).clamp(plot.top(), plot.bottom());
        line.push(pos2(x_of(*ts), y));
    }
    if line.len() > 1 {
        painter.add(egui::Shape::line(
            line,
            Stroke::new(1.6, Color32::from_rgb(235, 238, 245)),
        ));
    }

    // 大单气泡 + 悬停信息
    let mut bubble_hits: Vec<(Pos2, f32, &LargeTrade)> = Vec::new();
    for trade in &period.bubbles {
        if trade.time_ms < window_start || trade.time_ms > now {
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
        painter.text(
            pos2(x, y - radius - 3.0),
            Align2::CENTER_BOTTOM,
            fmt_usd(trade.notional),
            FontId::proportional(9.5),
            Color32::from_white_alpha(228),
        );
        bubble_hits.push((pos2(x, y), radius, trade));
    }

    // 买卖挂单堆积实时标记（只统计当前价格范围内的挂单）
    let step = depth.ladder.group.as_f64().max(1e-12);
    let mut ask_levels: Vec<(f64, f64)> = Vec::new();
    let mut bid_levels: Vec<(f64, f64)> = Vec::new();
    for row in &depth.ladder.rows {
        let price = row.price.as_f64();
        if price < low || price > high || price <= 0.0 {
            continue;
        }
        if row.ask > 0.0 {
            ask_levels.push((price, price * row.ask));
        }
        if row.bid > 0.0 {
            bid_levels.push((price, price * row.bid));
        }
    }
    let ask_clusters = wall_clusters(ask_levels, step);
    let bid_clusters = wall_clusters(bid_levels, step);
    let mut max_wall = 0.0_f64;
    for (ask, clusters) in [(true, ask_clusters), (false, bid_clusters)] {
        for (index, (price, notional)) in clusters.iter().enumerate() {
            if *price < low || *price > high {
                continue;
            }
            max_wall = max_wall.max(*notional);
            let y = y_of(*price);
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
            let label = if ask {
                format!("卖 {}", fmt_usd(*notional))
            } else if index == 0 {
                format!("买 {} 承接", fmt_usd(*notional))
            } else {
                format!("买 {}", fmt_usd(*notional))
            };
            let pill_width = if label.contains("承接") { 112.0 } else { 78.0 };
            let pill = Rect::from_min_size(
                pos2(plot.left() + 4.0, y - 9.0),
                vec2(pill_width, 17.0),
            );
            painter.rect_filled(pill, 3.0, with_alpha(color, 95));
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.0),
                Color32::from_white_alpha(240),
            );
        }
    }

    // POC 线（VPVR 深度栏已删除，只保留这条参考线）
    if let Some(poc) = period.poc
        && poc >= low
        && poc <= high
        && window_start <= period.end_ms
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
            pos2(plot.left() + 4.0, y - 2.0),
            Align2::LEFT_BOTTOM,
            format!("POC {}", fmt_price(poc)),
            FontId::proportional(9.5),
            Color32::from_rgb(236, 173, 88),
        );
    }

    // 当前价线 + 价格标记
    if live_close > 0.0 {
        let y = y_of(live_close).clamp(plot.top(), plot.bottom());
        dashed_segment(
            &painter,
            pos2(plot.left(), y),
            pos2(plot.right(), y),
            Color32::from_white_alpha(80),
            1.0,
        );
        let tag = Rect::from_min_size(
            pos2(rect.right() - RIGHT_AXIS + 2.0, y - 9.0),
            vec2(RIGHT_AXIS - 8.0, 18.0),
        );
        painter.rect_filled(tag, 3.0, Color32::from_rgb(235, 235, 235));
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            fmt_price(live_close),
            FontId::proportional(9.5),
            Color32::from_rgb(15, 18, 24),
        );
    }

    // 底部 CVD / 每列 Delta
    draw_cvd(
        &painter,
        cvd_rect,
        period,
        flow,
        &bucket_time,
        window_start,
        now,
        &x_of,
        &y_of,
        Some((window_len, period_ms)),
    );

    // 顶部说明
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
            "滚动窗口 {}s · 气泡 ≥ {} · 最大挂单 ≥ {} · POC {}",
            period.end_ms.saturating_sub(period.open_ms) / 1000,
            fmt_usd(period.bubble_threshold),
            if max_wall > 0.0 { fmt_usd(max_wall) } else { "—".to_owned() },
            period.poc.map_or("—".to_owned(), fmt_price),
        ),
        FontId::proportional(10.0),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 34.0),
        Align2::LEFT_TOP,
        "热力图：底=逐笔成交流动性带（绿买/红卖），亮条=实时 L2 挂单深度；K线固定在右侧中间",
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

fn wall_clusters(mut levels: Vec<(f64, f64)>, step: f64) -> Vec<(f64, f64)> {
    if levels.is_empty() {
        return Vec::new();
    }
    let mean = levels.iter().map(|(_, notional)| *notional).sum::<f64>() / levels.len() as f64;
    let threshold = mean * 1.35;
    levels.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut clusters: Vec<(f64, f64, f64)> = Vec::new(); // (price*notional, notional, last price)
    for (price, notional) in levels {
        if notional < threshold {
            continue;
        }
        if let Some(last) = clusters.last_mut()
            && price - last.2 <= step * 4.0
        {
            last.0 += price * notional;
            last.1 += notional;
            last.2 = price;
            continue;
        }
        clusters.push((price * notional, notional, price));
    }
    let mut out: Vec<(f64, f64)> = clusters
        .into_iter()
        .map(|(weighted, notional, _)| (weighted / notional, notional))
        .collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(2);
    out
}

fn draw_depth_profile(
    painter: &Painter,
    rect: Rect,
    depth: &DepthSnapshot,
    low: f64,
    high: f64,
    y_of: &impl Fn(f64) -> f32,
) {
    painter.rect_filled(rect, 3.0, Color32::from_rgb(12, 16, 24));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        pos2(rect.left() + 5.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        "深度",
        FontId::proportional(9.5),
        theme::text_tertiary(),
    );
    let mut asks: Vec<(f64, f64)> = Vec::new();
    let mut bids: Vec<(f64, f64)> = Vec::new();
    let mut best_ask = f64::INFINITY;
    let mut best_bid = f64::NEG_INFINITY;
    for row in &depth.ladder.rows {
        let price = row.price.as_f64();
        if price <= 0.0 || price < low || price > high {
            continue;
        }
        if row.ask > 0.0 && (row.bid <= 0.0 || row.ask >= row.bid) {
            asks.push((price, row.ask));
            best_ask = best_ask.min(price);
        }
        if row.bid > 0.0 && (row.ask <= 0.0 || row.bid > row.ask) {
            bids.push((price, row.bid));
            best_bid = best_bid.max(price);
        }
    }
    let max_qty = asks
        .iter()
        .chain(bids.iter())
        .map(|(_, qty)| *qty)
        .fold(0.0_f64, f64::max);
    if max_qty <= 0.0 {
        return;
    }
    let level_count = (asks.len() + bids.len()).max(12);
    let bar_h = (rect.height() / level_count as f32).clamp(1.2, 6.0);
    let inner_left = rect.left() + 4.0;
    let usable = (rect.width() - 8.0).max(10.0);
    for (price, qty) in &asks {
        let y = y_of(*price);
        if y < rect.top() + 4.0 || y > rect.bottom() - 4.0 {
            continue;
        }
        let len = ((*qty / max_qty) as f32 * usable).max(2.0);
        painter.rect_filled(
            Rect::from_min_size(pos2(inner_left, y - bar_h / 2.0), vec2(len, bar_h)),
            0.0,
            Color32::from_rgba_unmultiplied(226, 125, 88, 205),
        );
    }
    for (price, qty) in &bids {
        let y = y_of(*price);
        if y < rect.top() + 4.0 || y > rect.bottom() - 4.0 {
            continue;
        }
        let len = ((*qty / max_qty) as f32 * usable).max(2.0);
        painter.rect_filled(
            Rect::from_min_size(pos2(inner_left, y - bar_h / 2.0), vec2(len, bar_h)),
            0.0,
            Color32::from_rgba_unmultiplied(72, 190, 160, 205),
        );
    }
    if best_bid.is_finite() && best_ask.is_finite() {
        let mid = (best_bid + best_ask) / 2.0;
        let y = y_of(mid);
        dashed_segment(
            painter,
            pos2(rect.left() + 2.0, y),
            pos2(rect.right() - 2.0, y),
            Color32::from_white_alpha(70),
            1.0,
        );
    }
    painter.text(
        pos2(rect.right() - 4.0, rect.bottom() - 4.0),
        Align2::RIGHT_BOTTOM,
        format!("{} 档", asks.len() + bids.len()),
        FontId::proportional(9.0),
        theme::text_tertiary(),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_cvd(
    painter: &Painter,
    rect: Rect,
    period: &orderflow::PeriodFlow,
    flow: &OrderFlow,
    bucket_time: &impl Fn(usize) -> i64,
    window_start: i64,
    window_end: i64,
    x_of: &impl Fn(i64) -> f32,
    y_of: &impl Fn(f64) -> f32,
    _extra: Option<(f64, i64)>,
) {
    painter.line_segment(
        [pos2(rect.left(), rect.top()), pos2(rect.right(), rect.top())],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );
    let cvd_now = period.cvd.last().copied().unwrap_or(0.0);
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
    let _ = (flow, y_of);
    let max_delta = period
        .buckets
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
    let bar_width = (rect.width() / period.buckets.len().max(1) as f32 * 0.7).clamp(1.0, 8.0);
    for (index, bucket) in period.buckets.iter().enumerate() {
        let ts = bucket_time(index);
        if ts < window_start || ts > window_end {
            continue;
        }
        let height = (bucket.delta.abs() / max_delta) as f32 * (half - 4.0);
        if height < 0.5 {
            continue;
        }
        let x = x_of(ts);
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
    let mut values = Vec::new();
    for (index, value) in period.cvd.iter().enumerate() {
        let ts = bucket_time(index);
        if ts >= window_start && ts <= window_end {
            values.push(*value);
        }
    }
    let (low, high) = if values.is_empty() {
        (0.0, 1.0)
    } else {
        values.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(low, high), value| (low.min(*value), high.max(*value)),
        )
    };
    let span = (high - low).max(1.0);
    let points: Vec<Pos2> = period
        .cvd
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let ts = bucket_time(index);
            if ts < window_start || ts > window_end {
                return None;
            }
            let y = rect.top() + 20.0 + ((high - value) / span) as f32 * (rect.height() - 28.0);
            Some(pos2(
                x_of(ts),
                y.clamp(rect.top() + 18.0, rect.bottom() - 4.0),
            ))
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

fn dashed_segment(painter: &Painter, from: Pos2, to: Pos2, color: Color32, width: f32) {
    let dash = 6.0;
    let gap = 5.0;
    let mut x = from.x;
    while x < to.x {
        let next = (x + dash).min(to.x);
        painter.line_segment([pos2(x, from.y), pos2(next, to.y)], Stroke::new(width, color));
        x += dash + gap;
    }
}

fn clock_hms(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|at| at.strftime("%H:%M:%S").to_string())
        .unwrap_or_default()
}

fn fmt_price(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        return "—".to_owned();
    }
    if value >= 1000.0 {
        let text = format!("{value:.1}");
        let (integer, fraction) = text.split_once('.').unwrap_or((&text, "0"));
        let integer = integer.parse::<i64>().unwrap_or(0);
        format!("{}.{}", thousands(integer), fraction)
    } else if value >= 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.4}")
    }
}

fn fmt_qty(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    let magnitude = value.abs();
    if magnitude >= 1_000_000.0 {
        format!("{:.1}M", value / 1_000_000.0)
    } else if magnitude >= 10_000.0 {
        format!("{:.1}K", value / 1_000.0)
    } else if magnitude >= 100.0 {
        format!("{value:.1}")
    } else if magnitude >= 1.0 {
        format!("{value:.3}")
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
