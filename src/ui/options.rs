//! 独立的「期权 K 线」窗口：只做期权/GEX。蜡烛图区左侧是价位标签槽，右侧是独立的
//! NET GEX 分布栏，互不遮挡；顶部可切换 profile（全部 / 0DTE / 周 / 月 / 季）。

use crate::clock::now_ms;
use crate::service::notify::Notify;
use crate::service::options::{self, Asset, Candle, Gex, GexProfile, Snapshot, Timeframe};
use crate::ui::{kit, theme};
use degenview_market_core::lock::lock;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke, Ui,
    pos2, vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const RIGHT_AXIS: f32 = 76.0;
const LEFT_GUTTER: f32 = 104.0;
const PROFILE_GAP: f32 = 10.0;
const TIME_AXIS: f32 = 24.0;
const TOP_RESERVE: f32 = 48.0;
const BG: Color32 = Color32::from_rgb(10, 13, 19);

struct State {
    asset: Asset,
    timeframe: Timeframe,
    profile: usize,
    show_mp: bool,
    show_em: bool,
    bars: f32,
    offset: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            asset: Asset::Btc,
            timeframe: Timeframe::M15,
            profile: 0,
            show_mp: false,
            show_em: false,
            bars: 150.0,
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
            .with_title("期权 K 线 · GEX")
            .with_inner_size([1400.0, 840.0])
            .with_min_inner_size([920.0, 560.0]),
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
    let profile_count = view.snapshot.as_ref().map_or(0, |snapshot| snapshot.gex.profiles.len());
    if profile_count > 0 {
        state.profile = state.profile.min(profile_count - 1);
    }

    egui::Panel::top("options-chart-top")
        .exact_size(46.0)
        .frame(
            egui::Frame::new()
                .fill(BG)
                .inner_margin(egui::Margin::ZERO),
        )
        .show(ui, |ui| header(ui, &mut state, view.snapshot.as_deref()));
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(BG)
                .inner_margin(egui::Margin::ZERO),
        )
        .show(ui, |ui| {
            if let Some(snapshot) = view.snapshot.as_deref() {
                chart(ui, &mut state, snapshot, view.error.as_deref());
            } else {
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
            }
        });
}

fn header(ui: &mut Ui, state: &mut State, snapshot: Option<&Snapshot>) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, 46.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(14.0);
            ui.label(kit::text("期权 K 线", 16.0, kit::SEMIBOLD, theme::text_primary()));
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
                state.profile = 0;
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
            if let Some(snapshot) = snapshot {
                let labels: Vec<String> = snapshot
                    .gex
                    .profiles
                    .iter()
                    .map(|profile| profile.label.to_owned())
                    .collect();
                if labels.len() > 1 {
                    ui.add_space(12.0);
                    ui.label(kit::text(
                        "期限",
                        kit::size::CAPTION,
                        kit::REGULAR,
                        theme::text_tertiary(),
                    ));
                    if let Some(picked) = kit::menu_picker(ui, 86.0, &labels, state.profile, true) {
                        state.profile = picked;
                    }
                }
            }
            ui.add_space(10.0);
            ui.checkbox(&mut state.show_mp, "最大痛点");
            ui.checkbox(&mut state.show_em, "期望区间");
            ui.label(kit::text(
                "说明",
                kit::size::CAPTION,
                kit::REGULAR,
                theme::text_tertiary(),
            ))
            .on_hover_text(
                "FLIP：伽马翻转点（HVL），其上市场伽马为正，其下为负。\nP1 / P2：看涨墙（Call 侧阻力位）。\nN1 / N2：看跌墙（Put 侧支撑位）。\nMP：最大痛点（默认隐藏）。\nEM HIGH / EM LOW：1 日期望波动区间（默认隐藏）。\nSPOT：实时现货价格。",
            );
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
        let bar_width = ((rect.width() - LEFT_GUTTER - RIGHT_AXIS) / state.bars).max(1.0);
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

    let profile_width = (rect.width() * 0.19).clamp(150.0, 230.0);
    let content_right = rect.right() - RIGHT_AXIS;
    let plot_right = content_right - profile_width - PROFILE_GAP;
    let plot_left = rect.left() + LEFT_GUTTER;
    if plot_right - plot_left < 120.0 {
        return;
    }
    let time_bottom = rect.bottom() - TIME_AXIS;
    let volume_height = 42.0;
    let vol_rect = Rect::from_min_max(
        pos2(plot_left, time_bottom - volume_height),
        pos2(plot_right, time_bottom - 4.0),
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
    let profile = gex
        .profiles
        .get(state.profile)
        .or_else(|| gex.profiles.first());
    let Some(profile) = profile else {
        return;
    };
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
    for value in [profile.em_low, profile.em_high, profile.flip] {
        if let Some(value) = value {
            low = low.min(value);
            high = high.max(value);
        }
    }
    for value in [profile.p1, profile.n1] {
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
    let axis_x = content_right + 8.0;

    painter.rect_filled(profile_rect, 0.0, Color32::from_rgba_unmultiplied(14, 19, 29, 255));
    painter.rect_stroke(
        profile_rect,
        0.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        egui::StrokeKind::Inside,
    );

    // 网格与价格轴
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
    let time_step = (visible.len() / 7).max(1);
    for index in (0..visible.len()).step_by(time_step) {
        let x = x_of(index);
        painter.line_segment([pos2(x, plot.top()), pos2(x, time_bottom)], Stroke::new(1.0, grid));
        painter.text(
            pos2(x, time_bottom + 6.0),
            Align2::CENTER_TOP,
            time_label(visible[index].open_ms, state.timeframe),
            FontId::proportional(10.0),
            theme::text_tertiary(),
        );
    }
    painter.line_segment(
        [pos2(content_right, plot.top()), pos2(content_right, time_bottom)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );

    // 1D 预期波动带
    if state.show_em
        && let (Some(high_em), Some(low_em)) = (profile.em_high, profile.em_low)
    {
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

    // GEX 价位线与左侧标签
    let levels = gex_levels(profile, spot, state.show_mp, state.show_em);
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

    // NET GEX 独立栏
    painter.text(
        profile_rect.left_top() + vec2(6.0, 5.0),
        Align2::LEFT_TOP,
        format!("净 GEX 分布 · {}", profile.label),
        FontId::proportional(10.5),
        theme::text_secondary(),
    );
    let max_abs = profile
        .rows
        .iter()
        .map(|row| row.net.abs())
        .fold(0.0_f64, f64::max);
    if max_abs > 0.0 {
        for row in &profile.rows {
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

    // 当前价线与右侧标签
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

    // 顶部说明（不挡 K 线）
    let first = &visible[0];
    let last = &visible[visible.len() - 1];
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        format!(
            "{} · {} · 区间 {:+.2}% · 更新 {}",
            state.asset.symbol(),
            state.timeframe.label(),
            (last.close - first.open) / first.open * 100.0,
            time_label(snapshot.fetched_ms, state.timeframe)
        ),
        FontId::proportional(11.5),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 19.0),
        Align2::LEFT_TOP,
        legend_line(profile, gex, state.show_mp, state.show_em),
        FontId::proportional(10.0),
        theme::text_secondary(),
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 33.0),
        Align2::LEFT_TOP,
        format!(
            "现价 {} · 净 GEX {} · IV分位 {} · DVOL {}",
            fmt_price(last.close),
            gex.total_gex.map_or("—".to_owned(), compact_signed),
            gex.iv_percentile.map_or("—".to_owned(), |value| format!("{value:.0}%")),
            gex.dvol.map_or("—".to_owned(), |value| format!("{value:.1}"))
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

struct Level {
    label: &'static str,
    value: Option<f64>,
    color: Color32,
    dashed: bool,
    width: f32,
}

fn gex_levels(profile: &GexProfile, spot: f64, show_mp: bool, show_em: bool) -> Vec<Level> {
    let mut levels = vec![
        Level {
            label: "翻转点",
            value: profile.flip,
            color: Color32::from_rgb(245, 200, 60),
            dashed: false,
            width: 2.0,
        },
        Level {
            label: "看涨墙1",
            value: profile.p1,
            color: Color32::from_rgb(80, 220, 120),
            dashed: false,
            width: 1.5,
        },
        Level {
            label: "看涨墙2",
            value: profile.p2,
            color: Color32::from_rgba_unmultiplied(80, 220, 120, 170),
            dashed: true,
            width: 1.0,
        },
        Level {
            label: "看跌墙1",
            value: profile.n1,
            color: Color32::from_rgb(245, 105, 90),
            dashed: false,
            width: 1.5,
        },
        Level {
            label: "看跌墙2",
            value: profile.n2,
            color: Color32::from_rgba_unmultiplied(245, 105, 90, 170),
            dashed: true,
            width: 1.0,
        },
        Level {
            label: "现货",
            value: (spot > 0.0).then_some(spot),
            color: Color32::from_white_alpha(170),
            dashed: true,
            width: 1.0,
        },
    ];
    if show_mp {
        levels.push(Level {
            label: "最大痛点",
            value: profile.max_pain,
            color: Color32::from_gray(155),
            dashed: true,
            width: 1.0,
        });
    }
    if show_em {
        levels.push(Level {
            label: "期望上沿",
            value: profile.em_high,
            color: Color32::from_rgb(90, 160, 255),
            dashed: true,
            width: 1.0,
        });
        levels.push(Level {
            label: "期望下沿",
            value: profile.em_low,
            color: Color32::from_rgb(90, 160, 255),
            dashed: true,
            width: 1.0,
        });
    }
    levels
}

fn legend_line(profile: &GexProfile, gex: &Gex, show_mp: bool, show_em: bool) -> String {
    let mut parts = Vec::new();
    if let Some(flip) = profile.flip {
        parts.push(format!("翻转点(HVL) {}", fmt_price(flip)));
    }
    if let Some(p1) = profile.p1 {
        parts.push(format!("看涨墙P1 {}", fmt_price(p1)));
    }
    if let Some(p2) = profile.p2 {
        parts.push(format!("看涨墙P2 {}", fmt_price(p2)));
    }
    if let Some(n1) = profile.n1 {
        parts.push(format!("看跌墙N1 {}", fmt_price(n1)));
    }
    if let Some(n2) = profile.n2 {
        parts.push(format!("看跌墙N2 {}", fmt_price(n2)));
    }
    if show_mp
        && let Some(mp) = profile.max_pain
    {
        parts.push(format!("最大痛点 {}", fmt_price(mp)));
    }
    if show_em
        && let (Some(low), Some(high)) = (profile.em_low, profile.em_high)
    {
        parts.push(format!("期望区间 {}–{}", fmt_price(low), fmt_price(high)));
    }
    if gex.spot > 0.0 {
        parts.push(format!("现货 {}", fmt_price(gex.spot)));
    }
    if let Some(total) = gex.total_gex {
        parts.push(format!("净 GEX {}", compact_signed(total)));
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
        Timeframe::M5 | Timeframe::M15 => at.strftime("%H:%M").to_string(),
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

fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
