//! The popup a chart's symbol name opens: a market to switch to (searched for or picked from
//! Favorites), or another timeframe for this chart alone.

use crate::i18n::tr;
use crate::model::watchlist::WatchlistInstrument;
use crate::ui::kit;
use crate::ui::theme;
use degenview_market_core::{DataSource, Timeframe};
use eframe::egui::{self, Response};

/// What the popup picked: the market picker, a Favorites row, or a timeframe for the chart.
#[derive(Default)]
pub(super) struct Pick {
    pub symbol: bool,
    pub market: Option<WatchlistInstrument>,
    pub timeframe: Option<Timeframe>,
}

/// The popup under the chart's symbol `name`: `favorites` first, then the search, then
/// `current`'s timeframe list. `None` while nothing was picked, and for a market with nothing to
/// pick (a CoinMarketCap gauge).
pub(super) fn show(
    name: &Response,
    current: Option<Timeframe>,
    source: DataSource,
    favorites: &[WatchlistInstrument],
) -> Option<Pick> {
    if source == DataSource::CoinMarketCap {
        return None;
    }
    egui::Popup::menu(name)
        .frame(kit::menu_frame())
        .align(egui::RectAlign::BOTTOM_START)
        .gap(4.0)
        .show(|ui| {
            ui.set_width(248.0);
            let mut pick = Pick::default();
            if !favorites.is_empty() {
                ui.label(
                    egui::RichText::new(tr!("Favorites"))
                        .size(11.0)
                        .color(theme::text_secondary()),
                );
                egui::ScrollArea::vertical()
                    .max_height(190.0)
                    .show(ui, |ui| {
                        for item in favorites {
                            let label = item.shown_name().to_owned();
                            if kit::menu_row(ui, kit::MenuRow::new(&label)).clicked() {
                                pick.market = Some(item.clone());
                            }
                        }
                    });
                ui.add_space(4.0);
            }
            if kit::menu_row(ui, kit::MenuRow::new(tr!("Search symbol"))).clicked() {
                pick.symbol = true;
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(tr!("Timeframe"))
                    .size(11.0)
                    .color(theme::text_secondary()),
            );
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for timeframe in Timeframe::PRESETS {
                    let chosen = current == Some(timeframe);
                    let chip = ui.selectable_label(
                        chosen,
                        egui::RichText::new(timeframe.label()).size(12.0),
                    );
                    if chip.clicked() && !chosen {
                        pick.timeframe = Some(timeframe);
                    }
                }
            });
            if pick.symbol || pick.market.is_some() || pick.timeframe.is_some() {
                ui.close();
                Some(pick)
            } else {
                None
            }
        })
        .and_then(|shown| shown.inner)
}
