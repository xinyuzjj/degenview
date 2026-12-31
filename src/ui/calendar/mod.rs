//! Views of the economic calendar: the popover of a chart's marker and the panel listing a week.
//! What both say of a release is here.

mod countries;
pub mod panel;
pub mod release_popover;

use crate::i18n::tr;
use crate::service::image::icon;
use crate::ui::{kit, theme};
use degenview_calendar::{EconomicEvent, Importance};
use eframe::egui::{self, Color32, Rect, Sense, Ui, Vec2, pos2};

const FLAG: f32 = 14.0;

/// The economy's flag, or its room where it has none.
fn flag(ui: &mut Ui, country: &str) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(FLAG), Sense::hover());
    if ui.is_rect_visible(rect) {
        egui::Image::new(icon::country_flag_url(country))
            .fit_to_exact_size(rect.size())
            .show_loading_spinner(false)
            .paint_at(ui, rect);
    }
    response.on_hover_text(country.to_ascii_uppercase());
}

/// Three rising bars, as many of them lit as the release matters; none for a holiday.
fn importance_bars(ui: &mut Ui, importance: Importance) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(11.0, 10.0), Sense::hover());
    let (lit, color, tip) = match importance {
        Importance::None => return,
        Importance::Low => (1, theme::text_secondary(), tr!("Low importance")),
        Importance::Medium => (2, theme::event_release_medium(), tr!("Medium importance")),
        Importance::High => (3, theme::event_release(), tr!("High importance")),
    };
    for (at, height) in [4.0, 7.0, 10.0].into_iter().enumerate() {
        let left = rect.left() + at as f32 * 4.0;
        let bar = Rect::from_min_max(
            pos2(left, rect.bottom() - height),
            pos2(left + 3.0, rect.bottom()),
        );
        let fill = if at < lit {
            color
        } else {
            theme::quaternary(1.0)
        };
        ui.painter().rect_filled(bar, 1.0, fill);
    }
    response.on_hover_text(tip);
}

/// The release's name in Chinese when the interface is Chinese and the name is known.
fn display_name(release: &EconomicEvent) -> String {
    if crate::i18n::current().tag().starts_with("zh") {
        if let Some(chinese) = degenview_calendar::naming::chinese_name(&release.name) {
            return chinese;
        }
    }
    release.name.clone()
}

/// What the actual against the forecast reads as for risk assets, in the interface's language.
fn direction_text(direction: degenview_calendar::naming::Direction) -> (&'static str, Color32) {
    use degenview_calendar::naming::Direction;
    let chinese = crate::i18n::current().tag().starts_with("zh");
    match direction {
        Direction::Bullish => (
            if chinese { "偏多" } else { "Bullish" },
            theme::up(),
        ),
        Direction::Bearish => (
            if chinese { "偏空" } else { "Bearish" },
            theme::down(),
        ),
        Direction::Flat => (
            if chinese { "符合预期" } else { "In line" },
            theme::text_secondary(),
        ),
    }
}

/// Actual, forecast and prior in three columns. Nothing for a speech or a meeting, which has
/// none, and no actual before `now_ms` has reached the release: a replay has none for what came
/// out later.
fn figures(ui: &mut Ui, release: &EconomicEvent, now_ms: i64) {
    let actual = release.actual.filter(|_| release.at_ms <= now_ms);
    if actual.is_none() && release.forecast.is_none() && release.prior.is_none() {
        return;
    }
    ui.add_space(4.0);
    ui.columns(3, |columns| {
        let figures = [
            (tr!("Actual"), actual),
            (tr!("Forecast"), release.forecast),
            (tr!("Prior"), release.prior),
        ];
        for (column, (label, value)) in columns.iter_mut().zip(figures) {
            column.spacing_mut().item_spacing.y = 2.0;
            column.label(kit::text(
                label,
                kit::size::SUBHEADLINE,
                kit::REGULAR,
                theme::text_secondary(),
            ));
            column.label(kit::text(
                release.figure(value),
                kit::size::CALLOUT,
                kit::MEDIUM,
                theme::text_primary(),
            ));
        }
    });
    let known = degenview_calendar::naming::direction(
        &release.name,
        release.sector,
        actual,
        release.forecast,
        release.digits,
    );
    let outlook = degenview_calendar::naming::outlook(
        &release.name,
        release.sector,
        release.forecast,
        release.prior,
        release.digits,
    );
    if let Some(direction) = known.or(outlook) {
        let (mut text, color) = direction_text(direction);
        if known.is_none() {
            text = if crate::i18n::current().tag().starts_with("zh") {
                match direction {
                    degenview_calendar::naming::Direction::Bullish => "预期偏多",
                    degenview_calendar::naming::Direction::Bearish => "预期偏空",
                    degenview_calendar::naming::Direction::Flat => "预期持平",
                }
            } else {
                match direction {
                    degenview_calendar::naming::Direction::Bullish => "Forecast leans bullish",
                    degenview_calendar::naming::Direction::Bearish => "Forecast leans bearish",
                    degenview_calendar::naming::Direction::Flat => "Forecast in line",
                }
            };
        }
        ui.add_space(4.0);
        ui.label(kit::text(text, kit::size::SUBHEADLINE, kit::MEDIUM, color));
    }
}
