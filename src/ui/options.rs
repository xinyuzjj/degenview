//! 独立的「期权 K 线」窗口：蜡烛图区不再被 NET GEX 分布遮挡——GEX 条放在蜡烛右侧的独立栏里，
//! 左侧留价位标签，下方是 Delta/CVD 副图和成交量；最右侧是 Binance 永续订单流侧栏。

use crate::clock::now_ms;
use crate::service::notify::Notify;
use crate::service::options::{self, Asset, BookLevel, Candle, Gex, LargeTrade, Snapshot, Timeframe};
use crate::ui::kit;
use crate::ui::theme;
use degenview_market_core::lock::lock;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke, Ui,
    pos2, vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const PRICE_AXIS_WIDTH: f32 = 76.0;
const LEFT_GUTTER: f32 = 86.0;
const PROFILE_GAP: f32 = 10.0;
const TIME_AXIS_HEIGHT: f32 = 24.0;
const TOP_RESERVE: f32 = 44.0;
const BG: Color32 = Color32::from_rgb(10, 13, 19);

struct State {
    asset: Asset,
    timeframe: Timeframe,
    bars: f32,
    offset: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            asset: Asset::Btc,
            timeframe: Timeframe::M15,
            bars: 140.0,
            offset: 0.0,
        }
    }
}

static OPEN: AtomicBool = AtomicBool::new(true);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("degenview-options-chart")
}

pub fn open(ctx: &egui::Context) {
    OPEN.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

pub fn sync_viewport(ctx: &egui::Context) {
    if !OPEN.load(Ordering::SeqCst) {
        return;
    }
    let builder = crate::ui::window::chrome::branded(
        egui::ViewportBuilder::default()
            .with_title("期权 K 线 · GEX / 订单流")
            .with_inner_size([1500.0, 860.0])
            .with_min_inner_size([1100.0, 600.0]),
    );
    ctx.show_viewport_deferred(viewport_id(), builder, |ui, _class| show(ui));
}

fn show(ui: &mut Ui) {
    if ui.input(|input| input.viewport().close_requested()) {
        OPEN.store(false, Ordering::SeqCst);
        return;
    }
    let mut state = lock(&STATE);
    ui.ctx().request_repaint_after(Duration::from_secs(2));
    let notify = Notify::from(ui.ctx());
    let view = options::view(state.asset, state.timeframe, now_ms(), &notify);

    egui::Panel::top("options-chart-top")
        .exact_size(46.0)
        .frame(
            egui::Frame::new()
                .fill(BG)
                .inner_margin(egui::Margin::ZERO),
        )
        .show(ui, |ui| header(ui, &mut state));

    if let Some(snapshot) = view.snapshot.as_deref() {
        egui::Panel::right("options-flow-panel")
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
                order_flow_panel(ui, state.asset, snapshot, view.error.as_deref());
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| chart(ui, &mut state, snapshot, view.error.as_deref()));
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
                            "正在拉取 Binance K 线与 gexmonitor GEX 数据…",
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
            ui.label(kit::text(
                "期权 K 线",
                16.0,
                kit::SEMIBOLD,
                theme::text_primary(),
            ));
            ui.add_space(14.0);
            let mut asset = state.asset;
            kit::segmented(
                ui,
                ui.make_persistent_id("options-chart-asset"),
                &Asset::ALL.map(|asset| (asset, asset.code())),
                &mut asset,
            );
            if asset != state.asset {
                state.asset = asset;
                state.offset = 0.0;
            }
            ui.add_space(10.0);
            let mut timeframe = state.timeframe;
            kit::segmented(
                ui,
                ui.make_persistent_id("options-chart-timeframe"),
                &Timeframe::ALL.map(|timeframe| (timeframe, timeframe.label())),
                &mut timeframe,
            );
            if timeframe != state.timeframe {
                state.timeframe = timeframe;
                state.offset = 0.0;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                ui.label(kit::text(
                    "gexmonitor.com · Binance 永续 · 15s 刷新",
                    kit::size::CAPTION,
                    kit::REGULAR,
                    theme::text_tertiary(),
                ));
            });
        },
    );
}

fn chart(ui: &mut Ui, state: &mut State, snapshot: &Snapshot, error: Option<&str>) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BG);
    if response.hovered() {
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.01 {
            state.bars = (state.bars * (1.0 - scroll * 0.0018)).clamp(50.0, 320.0);
        }
    }
    let total = snapshot.candles.len();
    if total == 0 {
        return;
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        let dx = ui.input(|input| input.pointer.delta().x);
        let bar_width = ((rect.width() - LEFT_GUTTER - PRICE_AXIS_WIDTH) / state.bars).max(1.0);
        state.offset = (state.offset + dx / bar_width)
            .clamp(0.0, (total as f32 - state.bars).max(0.0));
    }
    state.bars = state.bars.clamp(50.0, 320.0);
    state.offset = state
        .offset
        .clamp(0.0, (total as f32 - state.bars).max(0.0));
    let bars = state.bars.round().max(2.0) as usize;
    let end = total.saturating_sub(state.offset.round() as usize);
    let start = end.saturating_sub(bars);
    let visible = &snapshot.candles[start..end];
    if visible.is_empty() {
        return;
    }

    // 布局：左侧价位标签槽 | 蜡烛区 | 净 GEX 独立栏 | 右侧价格轴
    let profile_width = (rect.width() * 0.17).clamp(140.0, 210.0);
    let content_right = rect.right() - PRICE_AXIS_WIDTH;
    let plot_right = content_right - profile_width - PROFILE_GAP;
    let plot_left = rect.left() + LEFT_GUTTER;
    if plot_right - plot_left < 120.0 {
        return;
    }
    let time_bottom = rect.bottom() - TIME_AXIS_HEIGHT;
    let delta_height = (rect.height() * 0.14).clamp(78.0, 118.0);
    let delta_rect = Rect::from_min_max(
        pos2(plot_left, time_bottom - delta_height),
        pos2(plot_right, time_bottom),
    );
    let volume_height = 36.0;
    let vol_rect = Rect::from_min_max(
        pos2(plot_left, delta_rect.top() - volume_height - 4.0),
        pos2(plot_right, delta_rect.top() - 4.0),
    );
    let plot = Rect::from_min_max(
        pos2(plot_left, rect.top() + TOP_RESERVE),
        pos2(plot_right, vol_rect.top() - 4.0),
    );
    if plot.height() < 80.0 {
        return;
    }
    let profile_rect = Rect::from_min_max(
        pos2(plot_right + PROFILE_GAP, plot.top()),
        pos2(content_right, plot.bottom()),
    );

    let gex = &snapshot.gex;
    let flow = &snapshot.flow;
    let spot = gex.spot;
    let mut low = visible
        .iter()
        .map(|candle| candle.low)
        .fold(f64::INFINITY, f64::min);
    let mut high = visible
        .iter()
        .map(|candle| candle.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let padding = (high - low).max(spot * 0.002) * 0.06;
    low -= padding;
    high += padding;
    for value in [gex.em_low, gex.em_high, gex.flip] {
        if let Some(value) = value {
            low = low.min(value);
            high = high.max(value);
        }
    }
    for value in [gex.p1, gex.n1] {
        if let Some(value) = value
            && (value - spot).abs() <= spot * 0.10
        {
            low = low.min(value);
            high = high.max(value);
        }
    }
    if !(high > low) {
        low -= 1.0;
        high += 1.0;
    }
    let y_of = |price: f64| -> f32 {
        plot.bottom() - ((price - low) / (high - low)) as f32 * plot.height()
    };
    let step = plot.width() / visible.len() as f32;
    let x_of = |index: usize| -> f32 { plot.left() + (index as f32 + 0.5) * step };

    // 净 GEX 独立栏底色
    painter.rect_filled(
        profile_rect,
        0.0,
        Color32::from_rgba_unmultiplied(14, 19, 29, 255),
    );
    painter.rect_stroke(
        profile_rect,
        0.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        egui::StrokeKind::Inside,
    );

    // 价格网格与右侧价格轴
    let grid = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    let axis_x = content_right + 8.0;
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
    // 时间网格与底部时间轴
    let time_step = (visible.len() / 6).max(1);
    for index in (0..visible.len()).step_by(time_step) {
        let x = x_of(index);
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, time_bottom)],
            Stroke::new(1.0, grid),
        );
        painter.text(
            pos2(x, time_bottom + 6.0),
            Align2::CENTER_TOP,
            time_label(visible[index].open_ms, state.timeframe),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    painter.line_segment(
        [
            pos2(content_right, plot.top()),
            pos2(content_right, time_bottom),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );

    // 1D 预期波动带（只画在蜡烛区）
    if let (Some(high_em), Some(low_em)) = (gex.em_high, gex.em_low) {
        let top = y_of(high_em).min(y_of(low_em)).max(plot.top());
        let bottom = y_of(high_em).max(y_of(low_em)).min(plot.bottom());
        if bottom > top {
            painter.rect_filled(
                Rect::from_min_max(pos2(plot.left(), top), pos2(plot.right(), bottom)),
                0.0,
                Color32::from_rgba_unmultiplied(70, 150, 255, 24),
            );
        }
    }

    // 蜡烛与成交量
    let body_width = (step * 0.62).clamp(1.5, 12.0);
    let max_volume = visible
        .iter()
        .map(|candle| candle.volume)
        .fold(f64::NEG_INFINITY, f64::max)
        .max(1.0);
    for (index, candle) in visible.iter().enumerate() {
        let x = x_of(index);
        draw_candle(&painter, x, body_width, candle, &y_of);
        let bar_height =
            (candle.volume / max_volume).clamp(0.0, 1.0) as f32 * vol_rect.height().max(1.0);
        let color = direction_color(candle);
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x - body_width / 2.0, vol_rect.bottom() - bar_height),
                pos2(x + body_width / 2.0, vol_rect.bottom()),
            ),
            0.0,
            with_alpha(color, 120),
        );
    }
    painter.text(
        pos2(plot.left() - 8.0, vol_rect.center().y),
        Align2::RIGHT_CENTER,
        "VOL",
        FontId::proportional(10.0),
        theme::text_tertiary(),
    );

    // GEX 关键价位：竖线只穿过蜡烛区，标签放在左侧槽里
    let levels = gex_levels(gex);
    for level in &levels {
        if let Some(value) = level.value
            && value >= low
            && value <= high
        {
            let y = y_of(value);
            let from = pos2(plot.left(), y);
            let to = pos2(plot.right(), y);
            if level.dashed {
                dashed_segment(&painter, from, to, level.color, level.width);
            } else {
                painter.line_segment([from, to], Stroke::new(level.width, level.color));
            }
            painter.text(
                pos2(plot.left() - 8.0, y),
                Align2::RIGHT_CENTER,
                format!("{} {}", level.label, fmt_price(value)),
                FontId::proportional(9.5),
                level.color,
            );
        }
    }

    // 净 GEX 横向分布（独立栏，绝不再盖住 K 线）
    painter.text(
        profile_rect.left_top() + vec2(6.0, 5.0),
        Align2::LEFT_TOP,
        "NET GEX",
        FontId::proportional(10.5),
        theme::text_secondary(),
    );
    let max_abs = gex
        .rows
        .iter()
        .map(|row| row.net.abs())
        .fold(0.0_f64, f64::max);
    if max_abs > 0.0 {
        for row in &gex.rows {
            if row.net.abs() < 1.0 {
                continue;
            }
            let y = y_of(row.strike);
            if y < plot.top() + 20.0 || y > plot.bottom() {
                continue;
            }
            let length = (row.net.abs() / max_abs) as f32 * (profile_width - 12.0);
            if length < 1.0 {
                continue;
            }
            let color = if row.net >= 0.0 {
                Color32::from_rgb(77, 210, 130)
            } else {
                Color32::from_rgb(240, 100, 80)
            };
            let bar = Rect::from_min_max(
                pos2(profile_rect.right() - 2.0 - length, y - 2.5),
                pos2(profile_rect.right() - 2.0, y + 2.5),
            );
            painter.rect_filled(bar, 0.0, color);
            if length > 38.0 {
                painter.text(
                    pos2(bar.left() - 4.0, y),
                    Align2::RIGHT_CENTER,
                    compact_signed(row.net),
                    FontId::proportional(9.0),
                    color,
                );
            }
        }
    }

    // 当前价线（蜡烛区 + 分布栏）与右侧标签
    if let Some(last) = visible.last() {
        let y = y_of(last.close);
        dashed_segment(
            &painter,
            pos2(plot.left(), y),
            pos2(content_right, y),
            Color32::from_white_alpha(110),
            1.0,
        );
        let tag = Rect::from_min_size(pos2(content_right + 2.0, y - 9.0), vec2(70.0, 18.0));
        painter.rect_filled(tag, 3.0, Color32::from_rgb(235, 235, 235));
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            fmt_price(last.close),
            FontId::proportional(10.5),
            Color32::from_rgb(15, 18, 24),
        );
    }

    // Delta / CVD 副图
    draw_flow_pane(
        &painter,
        delta_rect,
        &snapshot.candles,
        start,
        end,
        flow,
        &x_of,
    );
    painter.text(
        pos2(plot.left() - 8.0, delta_rect.top() + 8.0),
        Align2::RIGHT_TOP,
        "DELTA\nCVD",
        FontId::proportional(10.0),
        theme::text_tertiary(),
    );

    // 顶部说明（在顶部保留区，不挡 K 线）
    let first = &visible[0];
    let last = &visible[visible.len() - 1];
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 5.0),
        Align2::LEFT_TOP,
        format!(
            "{} · {} · 区间 {:+.2}% · 更新 {}",
            state.asset.symbol(),
            state.timeframe.label(),
            (last.close - first.open) / first.open * 100.0,
            time_label(snapshot.fetched_ms, Timeframe::M15)
        ),
        FontId::proportional(11.5),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 20.0),
        Align2::LEFT_TOP,
        legend_line(gex),
        FontId::proportional(10.0),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 33.0),
        Align2::LEFT_TOP,
        format!(
            "5m Delta {} · 大单 {} 笔 · 盘口买占 {}",
            fmt_signed_usd(flow.flow_5m_buy - flow.flow_5m_sell),
            flow.large_trades.len(),
            flow.bid_share
                .map_or("—".to_owned(), |share| format!("{share:.1}%"))
        ),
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
            "滚轮缩放 · 左键拖动平移",
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_flow_pane(
    painter: &Painter,
    rect: Rect,
    candles: &[Candle],
    start: usize,
    end: usize,
    flow: &options::OrderFlow,
    x_of: &impl Fn(usize) -> f32,
) {
    painter.line_segment(
        [
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.top()),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );
    painter.text(
        pos2(rect.left() + 6.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        format!(
            "5m 主动买 {} / 卖 {} / Delta {}",
            fmt_usd(flow.flow_5m_buy),
            fmt_usd(flow.flow_5m_sell),
            fmt_signed_usd(flow.flow_5m_buy - flow.flow_5m_sell)
        ),
        FontId::proportional(10.0),
        theme::text_secondary(),
    );
    let mut running = 0.0;
    let delta: Vec<f64> = candles
        .iter()
        .map(|candle| 2.0 * candle.taker_buy_quote - candle.quote_volume)
        .collect();
    let mut cvd = Vec::with_capacity(delta.len());
    for value in &delta {
        running += *value;
        cvd.push(running);
    }
    let visible_delta = &delta[start..end];
    let visible_cvd = &cvd[start..end];
    let max_delta = visible_delta
        .iter()
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let zero_y = rect.center().y + 8.0;
    let half = (rect.bottom() - 4.0 - zero_y).max(4.0);
    painter.line_segment(
        [
            pos2(rect.left(), zero_y),
            pos2(rect.right(), zero_y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );
    let bar_width = ((rect.width() / visible_delta.len().max(1) as f32) * 0.62).clamp(1.0, 10.0);
    for (index, value) in visible_delta.iter().enumerate() {
        let x = x_of(start + index);
        let height = (value.abs() / max_delta) as f32 * (half - 4.0);
        if height < 0.5 {
            continue;
        }
        let color = if *value >= 0.0 {
            with_alpha(theme::up(), 190)
        } else {
            with_alpha(theme::down(), 190)
        };
        let (top, bottom) = if *value >= 0.0 {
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
    let (cvd_min, cvd_max) = visible_cvd.iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(low, high), value| (low.min(*value), high.max(*value)),
    );
    let cvd_span = (cvd_max - cvd_min).max(1.0);
    let points: Vec<Pos2> = visible_cvd
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let y = rect.top() + 20.0
                + ((cvd_max - value) / cvd_span) as f32 * (rect.height() - 28.0);
            pos2(x_of(start + index), y.clamp(rect.top() + 18.0, rect.bottom() - 4.0))
        })
        .collect();
    if points.len() > 1 {
        painter.add(egui::Shape::line(
            points,
            Stroke::new(1.5, Color32::from_rgb(232, 205, 95)),
        ));
    }
    let last_cvd = visible_cvd.last().copied().unwrap_or(0.0);
    painter.text(
        pos2(rect.right() - 4.0, rect.top() + 4.0),
        Align2::RIGHT_TOP,
        format!("CVD {}", fmt_signed_usd(last_cvd)),
        FontId::proportional(10.0),
        Color32::from_rgb(232, 205, 95),
    );
}

fn order_flow_panel(ui: &mut Ui, asset: Asset, snapshot: &Snapshot, error: Option<&str>) {
    let flow = &snapshot.flow;
    egui::ScrollArea::vertical()
        .id_salt("options-orderflow-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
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
            });

            ui.add_space(8.0);
            heading(ui, "大单成交 ≥ $100K");
            section(ui, |ui| {
                if flow.large_trades.is_empty() {
                    ui.label(kit::text(
                        "近期 1000 笔成交中没有 ≥ $100K 的大单",
                        kit::size::CAPTION,
                        kit::REGULAR,
                        theme::text_tertiary(),
                    ));
                } else {
                    for trade in &flow.large_trades {
                        large_trade_row(ui, trade);
                    }
                }
            });

            ui.add_space(8.0);
            heading(ui, "盘口深度（L2）");
            if let Some(share) = flow.bid_share {
                ui.label(kit::text(
                    format!("±0.5% 买盘占比 {share:.1}%"),
                    kit::size::CAPTION,
                    kit::REGULAR,
                    theme::text_tertiary(),
                ));
                ui.add_space(4.0);
            }
            section(ui, |ui| {
                for level in flow.asks.iter().rev() {
                    book_row(ui, level, false);
                }
                if let (Some(ask), Some(bid)) = (flow.asks.first(), flow.bids.first()) {
                    let mid = (ask.price + bid.price) / 2.0;
                    ui.label(kit::text(
                        format!("中间价 {}", fmt_price(mid)),
                        kit::size::CAPTION,
                        kit::SEMIBOLD,
                        theme::text_secondary(),
                    ));
                }
                for level in &flow.bids {
                    book_row(ui, level, true);
                }
            });

            ui.add_space(8.0);
            heading(ui, "合约信息");
            section(ui, |ui| {
                if let (Some(high), Some(low)) = (flow.high24, flow.low24) {
                    value_row(
                        ui,
                        "24h 高 / 低",
                        &format!("{} / {}", fmt_price(high), fmt_price(low)),
                        theme::text_primary(),
                    );
                }
                if let Some(turnover) = flow.quote_volume24 {
                    value_row(ui, "24h 成交额", &fmt_usd(turnover), theme::text_primary());
                }
                if let Some(open_interest) = flow.open_interest {
                    value_row(
                        ui,
                        "持仓量 OI",
                        &format!("{:.0} {}", open_interest, asset.code()),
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
                if let Some(mark) = flow.mark_price {
                    value_row(ui, "标记价格", &fmt_price(mark), theme::text_primary());
                }
            });

            if let Some(error) = error {
                ui.add_space(8.0);
                ui.label(kit::text(
                    format!("刷新失败，显示上次数据：{error}"),
                    kit::size::CAPTION,
                    kit::REGULAR,
                    theme::text_tertiary(),
                ));
            }
            ui.add_space(8.0);
            ui.label(kit::text(
                "数据：Binance 永续 K 线 / aggTrade / depth / premiumIndex / openInterest；GEX：gexmonitor.com",
                kit::size::CAPTION,
                kit::REGULAR,
                theme::text_tertiary(),
            ));
        });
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

fn book_row(ui: &mut Ui, level: &BookLevel, bid: bool) {
    let base = if bid {
        Color32::from_rgb(102, 201, 135)
    } else {
        Color32::from_rgb(229, 115, 100)
    };
    let wall = level.wall;
    ui.horizontal(|ui| {
        ui.label(kit::text(
            format!(
                "{}{}",
                if wall { "● " } else { "  " },
                fmt_price(level.price)
            ),
            kit::size::CAPTION,
            if wall { kit::SEMIBOLD } else { kit::REGULAR },
            base,
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(kit::text(
                fmt_usd(level.cumulative),
                kit::size::CAPTION,
                kit::REGULAR,
                theme::text_tertiary(),
            ));
            ui.add_space(10.0);
            ui.label(kit::text(
                fmt_usd(level.notional),
                kit::size::CAPTION,
                if wall { kit::SEMIBOLD } else { kit::REGULAR },
                base,
            ));
        });
    });
}

struct Level {
    label: &'static str,
    value: Option<f64>,
    color: Color32,
    dashed: bool,
    width: f32,
}

fn gex_levels(gex: &Gex) -> Vec<Level> {
    vec![
        Level {
            label: "FLIP",
            value: gex.flip,
            color: Color32::from_rgb(245, 200, 60),
            dashed: false,
            width: 2.0,
        },
        Level {
            label: "P1",
            value: gex.p1,
            color: Color32::from_rgb(80, 220, 120),
            dashed: false,
            width: 1.5,
        },
        Level {
            label: "P2",
            value: gex.p2,
            color: Color32::from_rgba_unmultiplied(80, 220, 120, 170),
            dashed: true,
            width: 1.0,
        },
        Level {
            label: "N1",
            value: gex.n1,
            color: Color32::from_rgb(245, 105, 90),
            dashed: false,
            width: 1.5,
        },
        Level {
            label: "N2",
            value: gex.n2,
            color: Color32::from_rgba_unmultiplied(245, 105, 90, 170),
            dashed: true,
            width: 1.0,
        },
        Level {
            label: "MP",
            value: gex.max_pain,
            color: Color32::from_gray(155),
            dashed: true,
            width: 1.0,
        },
        Level {
            label: "EM+",
            value: gex.em_high,
            color: Color32::from_rgb(90, 160, 255),
            dashed: true,
            width: 1.0,
        },
        Level {
            label: "EM-",
            value: gex.em_low,
            color: Color32::from_rgb(90, 160, 255),
            dashed: true,
            width: 1.0,
        },
    ]
}

fn legend_line(gex: &Gex) -> String {
    let mut parts = Vec::new();
    if let Some(flip) = gex.flip {
        parts.push(format!("FLIP {}", fmt_price(flip)));
    }
    if let Some(p1) = gex.p1 {
        parts.push(format!("P1 {}", fmt_price(p1)));
    }
    if let Some(p2) = gex.p2 {
        parts.push(format!("P2 {}", fmt_price(p2)));
    }
    if let Some(n1) = gex.n1 {
        parts.push(format!("N1 {}", fmt_price(n1)));
    }
    if let Some(n2) = gex.n2 {
        parts.push(format!("N2 {}", fmt_price(n2)));
    }
    if let Some(mp) = gex.max_pain {
        parts.push(format!("MP {}", fmt_price(mp)));
    }
    if let (Some(low), Some(high)) = (gex.em_low, gex.em_high) {
        parts.push(format!("EM {}–{}", fmt_price(low), fmt_price(high)));
    }
    if let Some(total) = gex.total_gex {
        parts.push(format!("净 GEX {}", compact_signed(total)));
    }
    if let Some(percentile) = gex.iv_percentile {
        parts.push(format!("IV分位 {percentile:.0}%"));
    }
    if let Some(dvol) = gex.dvol {
        parts.push(format!("DVOL {dvol:.1}"));
    }
    if parts.is_empty() {
        "GEX 数据暂缺".to_owned()
    } else {
        parts.join(" · ")
    }
}

fn draw_candle(
    painter: &Painter,
    x: f32,
    body_width: f32,
    candle: &Candle,
    y_of: &impl Fn(f64) -> f32,
) {
    let color = direction_color(candle);
    painter.line_segment(
        [pos2(x, y_of(candle.high)), pos2(x, y_of(candle.low))],
        Stroke::new(1.0, color),
    );
    let y_open = y_of(candle.open);
    let y_close = y_of(candle.close);
    let top = y_open.min(y_close);
    let height = (y_open - y_close).abs().max(1.0);
    painter.rect_filled(
        Rect::from_min_size(
            pos2(x - body_width / 2.0, top),
            vec2(body_width, height),
        ),
        0.0,
        color,
    );
}

fn direction_color(candle: &Candle) -> Color32 {
    if candle.close >= candle.open {
        theme::up()
    } else {
        theme::down()
    }
}

fn dashed_segment(painter: &Painter, from: Pos2, to: Pos2, color: Color32, width: f32) {
    let dash = 7.0;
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

fn time_label(ms: i64, timeframe: Timeframe) -> String {
    let Ok(at) = jiff::Timestamp::from_millisecond(ms) else {
        return String::new();
    };
    match timeframe {
        Timeframe::D1 => at.strftime("%m-%d").to_string(),
        Timeframe::H4 | Timeframe::H1 => at.strftime("%m-%d %H:%M").to_string(),
        Timeframe::M15 => at.strftime("%H:%M").to_string(),
    }
}

fn clock_label(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|at| at.strftime("%H:%M:%S").to_string())
        .unwrap_or_default()
}

fn fmt_price(value: f64) -> String {
    if !value.is_finite() {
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

fn compact_signed(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude >= 1_000_000_000.0 {
        format!("{:+.2}B", value / 1_000_000_000.0)
    } else if magnitude >= 1_000_000.0 {
        format!("{:+.1}M", value / 1_000_000.0)
    } else if magnitude >= 1_000.0 {
        format!("{:+.1}K", value / 1_000.0)
    } else {
        format!("{value:+.0}")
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
