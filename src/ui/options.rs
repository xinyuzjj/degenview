//! 独立的「期权 K 线」窗口：Binance 永续蜡烛上叠加 gexmonitor 的 GEX 价位、1D 预期波动带
//! 和按行权价的净 GEX 分布。滚轮缩放，左键拖动平移。

use crate::clock::now_ms;
use crate::service::notify::Notify;
use crate::service::options::{self, Asset, Candle, Gex, Snapshot, Timeframe};
use crate::ui::kit;
use crate::ui::theme;
use degenview_market_core::lock::lock;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke, Ui, Vec2,
    pos2, vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const PRICE_AXIS_WIDTH: f32 = 78.0;
const TIME_AXIS_HEIGHT: f32 = 24.0;
const TOP_RESERVE: f32 = 52.0;

struct State {
    asset: Asset,
    timeframe: Timeframe,
    /// 可见蜡烛数（滚轮缩放）。
    bars: f32,
    /// 从最新一根向左隐藏的蜡烛数（拖动平移）。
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

/// 工具栏按钮：打开期权 K 线窗口（已打开就提到前面）。
pub fn open(ctx: &egui::Context) {
    OPEN.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

/// 主窗口每帧调用：开关都在时说明它要画，egui 就维持这个独立窗口。
pub fn sync_viewport(ctx: &egui::Context) {
    if !OPEN.load(Ordering::SeqCst) {
        return;
    }
    let builder = crate::ui::window::chrome::branded(
        egui::ViewportBuilder::default()
            .with_title("期权 K 线 · GEX")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([880.0, 540.0]),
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
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(10, 13, 19))
                .inner_margin(egui::Margin::ZERO),
        )
        .show(ui, |ui| {
            header(ui, &mut state);
            kit::panel_divider(ui);
            let notify = Notify::from(ui.ctx());
            let view = options::view(state.asset, state.timeframe, now_ms(), &notify);
            if let Some(snapshot) = view.snapshot.as_deref() {
                chart(ui, &mut state, snapshot, view.error.as_deref());
            } else if let Some(error) = view.error.as_deref() {
                ui.add_space(48.0);
                ui.vertical_centered(|ui| {
                    ui.label(kit::text(
                        error,
                        kit::size::CALLOUT,
                        kit::REGULAR,
                        theme::text_secondary(),
                    ));
                });
            } else {
                ui.add_space(48.0);
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.label(kit::text(
                        "正在拉取 Binance K 线与 gexmonitor GEX 数据…",
                        kit::size::CALLOUT,
                        kit::REGULAR,
                        theme::text_secondary(),
                    ));
                });
            }
        });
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
    painter.rect_filled(rect, 0.0, Color32::from_rgb(10, 13, 19));
    if response.hovered() {
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.01 {
            state.bars = (state.bars * (1.0 - scroll * 0.0018)).clamp(50.0, 320.0);
        }
    }

    let plot = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top() + TOP_RESERVE),
        pos2(
            rect.right() - PRICE_AXIS_WIDTH,
            rect.bottom() - TIME_AXIS_HEIGHT,
        ),
    );
    if plot.width() < 80.0 || plot.height() < 80.0 {
        return;
    }
    let total = snapshot.candles.len();
    if total == 0 {
        return;
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        let dx = ui.input(|input| input.pointer.delta().x);
        let bar_width = (plot.width() / state.bars).max(1.0);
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

    let gex = &snapshot.gex;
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

    // 价格网格与右侧价格轴
    let grid = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    let axis_text = theme::text_secondary();
    for tick in 0..=5 {
        let price = low + (high - low) * tick as f64 / 5.0;
        let y = y_of(price);
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, grid),
        );
        painter.text(
            pos2(plot.right() + 8.0, y),
            Align2::LEFT_CENTER,
            fmt_price(price),
            FontId::proportional(10.5),
            axis_text,
        );
    }
    // 时间网格与底部时间轴
    let time_step = (visible.len() / 6).max(1);
    for index in (0..visible.len()).step_by(time_step) {
        let x = plot.left() + (index as f32 + 0.5) * plot.width() / visible.len() as f32;
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, grid),
        );
        painter.text(
            pos2(x, plot.bottom() + 6.0),
            Align2::CENTER_TOP,
            time_label(visible[index].open_ms, state.timeframe),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    painter.line_segment(
        [
            pos2(plot.right(), plot.top()),
            pos2(plot.right(), rect.bottom() - TIME_AXIS_HEIGHT),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );

    // 1D 预期波动带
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
    let step = plot.width() / visible.len() as f32;
    let body_width = (step * 0.62).clamp(1.5, 12.0);
    let max_volume = visible
        .iter()
        .map(|candle| candle.volume)
        .fold(f64::NEG_INFINITY, f64::max)
        .max(1.0);
    let volume = Rect::from_min_max(
        pos2(plot.left(), plot.bottom() + 4.0),
        pos2(plot.right(), rect.bottom() - TIME_AXIS_HEIGHT - 1.0),
    );
    for (index, candle) in visible.iter().enumerate() {
        let x = plot.left() + (index as f32 + 0.5) * step;
        draw_candle(&painter, x, body_width, candle, &y_of);
        let bar_height =
            (candle.volume / max_volume).clamp(0.0, 1.0) as f32 * volume.height().max(1.0);
        let color = if candle.close >= candle.open {
            theme::up()
        } else {
            theme::down()
        };
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x - body_width / 2.0, volume.bottom() - bar_height),
                pos2(x + body_width / 2.0, volume.bottom()),
            ),
            0.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110),
        );
    }

    // GEX 关键价位（先画在蜡烛上，再被右侧净 GEX 条盖住）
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
        }
    }

    // 净 GEX 横向分布条（贴右，向左生长）
    let strip_width = (plot.width() * 0.22).clamp(150.0, 240.0);
    let strip = Rect::from_min_max(pos2(plot.right() - strip_width, plot.top()), plot.max);
    painter.rect_filled(
        strip,
        0.0,
        Color32::from_rgba_unmultiplied(9, 12, 18, 225),
    );
    painter.line_segment(
        [strip.left_top(), strip.left_bottom()],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30)),
    );
    painter.text(
        strip.left_top() + vec2(6.0, 5.0),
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
            if y < plot.top() + 18.0 || y > plot.bottom() {
                continue;
            }
            let length = (row.net.abs() / max_abs) as f32 * (strip_width - 12.0);
            if length < 1.0 {
                continue;
            }
            let color = if row.net >= 0.0 {
                Color32::from_rgb(77, 210, 130)
            } else {
                Color32::from_rgb(240, 100, 80)
            };
            let bar = Rect::from_min_max(
                pos2(strip.right() - 2.0 - length, y - 2.5),
                pos2(strip.right() - 2.0, y + 2.5),
            );
            painter.rect_filled(bar, 0.0, color);
            if length > 46.0 {
                painter.text(
                    pos2(bar.left() - 4.0, y),
                    Align2::RIGHT_CENTER,
                    compact_gex(row.net),
                    FontId::proportional(9.0),
                    color,
                );
            }
        }
    }

    // 价位文字（右侧，净 GEX 条左边）
    for level in &levels {
        if let Some(value) = level.value
            && value >= low
            && value <= high
        {
            let y = y_of(value);
            painter.text(
                pos2(strip.left() - 8.0, y),
                Align2::RIGHT_CENTER,
                format!("{} {}", level.label, fmt_price(value)),
                FontId::proportional(9.5),
                level.color,
            );
        }
    }

    // 最新价线与右侧标签
    if let Some(last) = visible.last() {
        let y = y_of(last.close);
        dashed_segment(
            &painter,
            pos2(plot.left(), y),
            pos2(plot.right(), y),
            Color32::from_white_alpha(130),
            1.0,
        );
        let tag = Rect::from_min_size(pos2(plot.right() + 2.0, y - 9.0), vec2(72.0, 18.0));
        painter.rect_filled(tag, 3.0, Color32::from_rgb(235, 235, 235));
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            fmt_price(last.close),
            FontId::proportional(10.5),
            Color32::from_rgb(15, 18, 24),
        );
    }

    // 顶部说明文字
    let first = &visible[0];
    let last = &visible[visible.len() - 1];
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 8.0),
        Align2::LEFT_TOP,
        format!(
            "{} · {} · 区间 {:.2}% · 更新 {}",
            state.asset.symbol(),
            state.timeframe.label(),
            (last.close - first.open) / first.open * 100.0,
            time_label(snapshot.fetched_ms, Timeframe::M15)
        ),
        FontId::proportional(11.5),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 26.0),
        Align2::LEFT_TOP,
        legend_line(gex),
        FontId::proportional(10.5),
        theme::text_secondary(),
    );
    if let Some(error) = error {
        painter.text(
            pos2(rect.left() + 12.0, rect.bottom() - 6.0),
            Align2::LEFT_BOTTOM,
            format!("刷新失败，显示上次数据：{error}"),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    } else {
        painter.text(
            pos2(rect.left() + 12.0, rect.bottom() - 6.0),
            Align2::LEFT_BOTTOM,
            "滚轮缩放 · 左键拖动平移",
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    let _ = response;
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
        parts.push(format!("净 GEX {}", compact_gex(total)));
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
    let color = if candle.close >= candle.open {
        theme::up()
    } else {
        theme::down()
    };
    painter.line_segment(
        [
            pos2(x, y_of(candle.high)),
            pos2(x, y_of(candle.low)),
        ],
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

fn compact_gex(value: f64) -> String {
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
