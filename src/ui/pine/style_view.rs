//! The Style page of a script's settings, ported from `PineStyleView`: one row per output the
//! script draws, with a visibility button and, where the script uses one fixed colour or width, a
//! colour well and a width stepper. A row the user changed shows a revert button. Stateless: it
//! reads the overrides and returns the next map when something changed.

use crate::i18n::tr;
use crate::ui::icons::{self, Icon};
use crate::ui::kit::{self, MEDIUM, REGULAR, size};
use crate::ui::theme;
use degenview_pine::outputs::LineStyle;
use degenview_pine::outputs::style_overrides::{
    ObjectKind, StyleAttribute, StyleKind, StyleOverrides, StyleRow,
};
use eframe::egui::{self, Align, Id, Layout, Margin, Rect, Sense, Ui, UiBuilder, vec2};
use std::collections::HashMap;

const ROW_HEIGHT: f32 = 36.0;
const GAP: f32 = 10.0;
const WIDTH_COLUMN: f32 = 54.0;
const STYLE_COLUMN: f32 = 68.0;
const COLOR_COLUMN: f32 = 38.0;
const BUTTON_COLUMN: f32 = 28.0;
/// The line widths a row offers, as TradingView does.
const WIDTHS: [usize; 4] = [1, 2, 3, 4];

pub fn show(
    ui: &mut Ui,
    rows: &[StyleRow],
    overrides: &HashMap<String, String>,
) -> Option<HashMap<String, String>> {
    let mut next = None;
    let style = StyleOverrides::new(overrides.clone());
    if !rows.is_empty() {
        heading(ui, "样式");
        kit::card_frame(false)
            .inner_margin(Margin::ZERO)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, row) in rows.iter().enumerate() {
                    if index > 0 {
                        let (line, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                        ui.painter()
                            .rect_filled(line, 0.0, theme::with_alpha(theme::separator(), 0.5));
                    }
                    if let Some(edited) = row_view(ui, row, &style, overrides) {
                        next = Some(edited);
                    }
                }
            });
    }
    if let Some(edited) = sections(ui, overrides) {
        next = Some(edited);
    }
    if has_per_bar_rows(rows) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(kit::text(
                    tr!(
                        "Outputs without a color well take their color bar by bar from the script."
                    ),
                    size::CAPTION + 0.5,
                    REGULAR,
                    theme::text_tertiary(),
                ))
                .wrap(),
            );
        });
    }
    next
}

/// A section title above its card.
fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(kit::text(
        title,
        size::SUBHEADLINE + 1.0,
        MEDIUM,
        theme::text_secondary(),
    ));
    ui.add_space(6.0);
}

/// The TV sections below the rows: 图形对象 (whole-object visibility) and 输出值 (price-scale
/// labels, status-line values and precision). Returns the next overrides when something changed.
fn sections(ui: &mut Ui, overrides: &HashMap<String, String>) -> Option<HashMap<String, String>> {
    let style = StyleOverrides::new(overrides.clone());
    let mut next = None;
    heading(ui, "图形对象");
    kit::card_frame(false)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for object in ObjectKind::ALL {
                let mut visible = !style.object_hidden(object);
                if ui.checkbox(&mut visible, object.label()).changed() {
                    next = Some(StyleOverrides::setting_object(
                        overrides.clone(),
                        object,
                        !visible,
                    ));
                }
            }
        });
    heading(ui, "输出值");
    kit::card_frame(false)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (key, title) in [
                ("output.priceScale.visible", "价格刻度标签"),
                ("output.statusLine.visible", "状态行值"),
            ] {
                let hidden = overrides
                    .get(key)
                    .is_some_and(|value| value == "false");
                let mut visible = !hidden;
                if ui.checkbox(&mut visible, title).changed() {
                    next = Some(StyleOverrides::setting_output_value(
                        overrides.clone(),
                        key,
                        !visible,
                    ));
                }
            }
            ui.horizontal(|ui| {
                ui.label(kit::text(
                    "数值精度",
                    size::SUBHEADLINE,
                    REGULAR,
                    theme::text_secondary(),
                ));
                let current = overrides
                    .get("output.precision")
                    .and_then(|text| text.parse::<i32>().ok())
                    .unwrap_or(-1);
                let mut choice = current;
                egui::ComboBox::from_id_salt("pine-style-precision")
                    .width(110.0)
                    .selected_text(if choice < 0 {
                        "系统预设".to_owned()
                    } else {
                        choice.to_string()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut choice, -1, "系统预设");
                        for digits in 0..=8 {
                            ui.selectable_value(&mut choice, digits, digits.to_string());
                        }
                    });
                if choice != current {
                    // shortcut: 精度覆盖只落键，尚未接入价格轴/状态行的格式化
                    let mut raw = overrides.clone();
                    if choice < 0 {
                        raw.remove("output.precision");
                    } else {
                        raw.insert("output.precision".to_owned(), choice.to_string());
                    }
                    next = Some(raw);
                }
            });
        });
    next
}

/// Whether any row's colour is computed by the script, so the footnote is worth showing.
pub fn has_per_bar_rows(rows: &[StyleRow]) -> bool {
    rows.iter()
        .any(|row| row.default_color.is_none() && !is_candle_part(row.kind))
}

/// A candle's body, wick or border, whose colour the chart may leave unsaid.
fn is_candle_part(kind: StyleKind) -> bool {
    matches!(
        kind,
        StyleKind::Candle | StyleKind::CandleWick | StyleKind::CandleBorder
    )
}

fn row_view(
    ui: &mut Ui,
    row: &StyleRow,
    style: &StyleOverrides,
    overrides: &HashMap<String, String>,
) -> Option<HashMap<String, String>> {
    let hidden = style.is_hidden(row.kind, row.output_id);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let id = Id::unique(("style-row", row.id()));
    let mut next = None;

    // Right to left: revert, visibility, colour, width — then the title takes what is left.
    let mut right = rect.right() - 12.0;
    let mut slot = |width: f32| {
        let slot = Rect::from_min_max(
            egui::pos2(right - width, rect.top()),
            egui::pos2(right, rect.bottom()),
        );
        right -= width + GAP;
        slot
    };
    let revert_slot = slot(BUTTON_COLUMN);
    let eye_slot = slot(BUTTON_COLUMN);
    let color_slot = slot(COLOR_COLUMN);
    let color_down_slot = slot(COLOR_COLUMN);
    let has_color_down = row.kind == StyleKind::Candle;
    let style_slot = slot(STYLE_COLUMN);
    let width_slot = slot(WIDTH_COLUMN);
    let has_line_style = matches!(row.kind, StyleKind::Plot | StyleKind::Hline);
    let title_right = right + GAP - 8.0;

    // The kind's glyph and the title.
    icons::paint(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.left() + 12.0 + 9.0, rect.center().y),
            vec2(13.0, 13.0),
        ),
        icon(row.kind),
        theme::text_secondary(),
    );
    let title = kit::galley(
        ui,
        &row.title,
        size::SUBHEADLINE + 1.0,
        MEDIUM,
        if hidden {
            theme::text_tertiary()
        } else {
            theme::text_primary()
        },
        (title_right - (rect.left() + 12.0 + 18.0 + 10.0)).max(40.0),
    );
    ui.painter().galley(
        egui::pos2(
            rect.left() + 12.0 + 18.0 + 10.0,
            rect.center().y - title.size().y / 2.0,
        ),
        title,
        theme::text_primary(),
    );

    let place = |ui: &mut Ui, slot: Rect, layout: Layout, add: &mut dyn FnMut(&mut Ui)| {
        ui.scope_builder(UiBuilder::new().max_rect(slot).layout(layout), |ui| add(ui));
    };

    if let Some(default_width) = row.default_width {
        let width = style.width(row.kind, row.output_id).unwrap_or(default_width);
        let labels: Vec<String> = WIDTHS.iter().map(usize::to_string).collect();
        let selected = WIDTHS
            .iter()
            .position(|candidate| *candidate == width)
            .unwrap_or(0);
        place(
            ui,
            width_slot,
            Layout::right_to_left(Align::Center),
            &mut |ui| {
                ui.add_enabled_ui(!hidden, |ui| {
                    if let Some(index) =
                        kit::menu_picker(ui, WIDTH_COLUMN, &labels, selected, true)
                    {
                        let value = WIDTHS[index];
                        next = Some(StyleOverrides::setting(
                            overrides.clone(),
                            row.kind,
                            row.output_id,
                            StyleAttribute::Width,
                            (value != default_width).then(|| value.to_string()),
                        ));
                    }
                })
                .response
                .on_hover_text(tr!("Line width"));
            },
        );
    }

    if has_line_style {
        let choices = [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted];
        let labels = ["实线".to_owned(), "虚线".to_owned(), "点线".to_owned()];
        let current = style.line_style(row.kind, row.output_id).unwrap_or_else(|| {
            if row.kind == StyleKind::Hline {
                LineStyle::Dashed
            } else {
                LineStyle::Solid
            }
        });
        let selected = choices
            .iter()
            .position(|choice| *choice == current)
            .unwrap_or(0);
        place(
            ui,
            style_slot,
            Layout::right_to_left(Align::Center),
            &mut |ui| {
                ui.add_enabled_ui(!hidden, |ui| {
                    if let Some(index) =
                        kit::menu_picker(ui, STYLE_COLUMN, &labels, selected, true)
                    {
                        next = Some(StyleOverrides::setting(
                            overrides.clone(),
                            row.kind,
                            row.output_id,
                            StyleAttribute::LineStyle,
                            Some(
                                match choices[index] {
                                    LineStyle::Dashed => "dashed",
                                    LineStyle::Dotted => "dotted",
                                    _ => "solid",
                                }
                                .to_owned(),
                            ),
                        ));
                    }
                })
                .response
                .on_hover_text("线型");
            },
        );
    }

    if let Some(default_color) = row.default_color {
        let current = style
            .color(row.kind, row.output_id)
            .unwrap_or(default_color);
        place(
            ui,
            color_slot,
            Layout::centered_and_justified(egui::Direction::LeftToRight),
            &mut |ui| {
                ui.add_enabled_ui(!hidden, |ui| {
                    let picked = kit::color_well(
                        ui,
                        vec2(COLOR_COLUMN - 6.0, 22.0),
                        &tr!("{output} color", output = row.title),
                        current.to_be_bytes(),
                        egui::color_picker::Alpha::OnlyBlend,
                    );
                    if let Some(color) = picked {
                        let rgba = u32::from_be_bytes(color);
                        next = Some(StyleOverrides::setting(
                            overrides.clone(),
                            row.kind,
                            row.output_id,
                            StyleAttribute::Color,
                            (rgba != default_color).then(|| StyleOverrides::hex(rgba)),
                        ));
                    }
                });
            },
        );
    }

    if has_color_down {
        place(
            ui,
            color_down_slot,
            Layout::centered_and_justified(egui::Direction::LeftToRight),
            &mut |ui| {
                let down_default = row.default_color.unwrap_or(0);
                let current = style
                    .color_down(row.kind, row.output_id)
                    .or_else(|| style.color(row.kind, row.output_id))
                    .unwrap_or(down_default);
                ui.add_enabled_ui(!hidden, |ui| {
                    let picked = kit::color_well(
                        ui,
                        vec2(COLOR_COLUMN - 6.0, 22.0),
                        "阴线颜色",
                        current.to_be_bytes(),
                        egui::color_picker::Alpha::OnlyBlend,
                    );
                    if let Some(color) = picked {
                        let rgba = u32::from_be_bytes(color);
                        next = Some(StyleOverrides::setting(
                            overrides.clone(),
                            row.kind,
                            row.output_id,
                            StyleAttribute::ColorDown,
                            (rgba != down_default)
                                .then(|| StyleOverrides::hex(rgba)),
                        ));
                    }
                });
            },
        );
    }

    place(
        ui,
        eye_slot,
        Layout::centered_and_justified(egui::Direction::LeftToRight),
        &mut |ui| {
            let mut visible = !hidden;
            if ui
                .add(egui::Checkbox::without_text(&mut visible))
                .changed()
            {
                next = Some(StyleOverrides::setting(
                    overrides.clone(),
                    row.kind,
                    row.output_id,
                    StyleAttribute::Visible,
                    (!visible).then(|| "false".to_owned()),
                ));
            }
        },
    );

    if style.has_changes(row) {
        let label = tr!("Revert {output} to the script's style", output = row.title);
        place(
            ui,
            revert_slot,
            Layout::centered_and_justified(egui::Direction::LeftToRight),
            &mut |ui| {
                if icons::button(ui, Icon::Undo, 24.0, theme::text_secondary(), &label).clicked() {
                    next = Some(StyleOverrides::cleared(overrides.clone(), row));
                }
            },
        );
    }
    next
}

fn icon(kind: StyleKind) -> Icon {
    match kind {
        StyleKind::Plot => Icon::ChartLine,
        StyleKind::Hline => Icon::Minus,
        StyleKind::Fill => Icon::RectFill,
        StyleKind::Marker => Icon::Triangle,
        StyleKind::Candle | StyleKind::CandleWick | StyleKind::CandleBorder => Icon::BarChart,
        StyleKind::Bgcolor => Icon::RectDashed,
        StyleKind::Barcolor => Icon::Paintbrush,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: StyleKind, color: Option<u32>, width: Option<usize>) -> StyleRow {
        StyleRow {
            kind,
            output_id: 0,
            title: "Plot 1".into(),
            default_color: color,
            default_width: width,
        }
    }

    #[test]
    fn the_footnote_shows_only_for_outputs_the_script_colours_per_bar() {
        assert!(!has_per_bar_rows(&[row(StyleKind::Plot, Some(1), Some(2))]));
        assert!(has_per_bar_rows(&[row(StyleKind::Plot, None, Some(2))]));
        assert!(!has_per_bar_rows(&[row(StyleKind::Candle, None, None)]));
    }

    #[test]
    fn the_page_draws_rows_with_and_without_overrides() {
        let rows = [
            row(StyleKind::Plot, Some(0xff00_00ff), Some(2)),
            row(StyleKind::Fill, None, None),
        ];
        let mut overrides = HashMap::new();
        overrides.insert("plot.0.visible".to_owned(), "false".to_owned());
        let ctx = egui::Context::default();
        for overrides in [HashMap::new(), overrides] {
            for _ in 0..2 {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    assert!(show(ui, &rows, &overrides).is_none(), "nothing clicked");
                });
                output.textures_delta.clear();
            }
        }
    }
}
