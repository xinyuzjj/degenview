//! 这个标签页的加密期权面板：停靠在右侧，和新闻面板一样可开关。

use super::ChartWorkspace;
use crate::ui;
use crate::ui::options::{self, PanelState};
use eframe::egui;

impl ChartWorkspace {
    pub(super) fn toggle_options_panel(&mut self) {
        self.options_panel = match self.options_panel {
            Some(_) => None,
            None => Some(PanelState::default()),
        };
    }

    pub(super) fn show_options_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = &mut self.options_panel else {
            return;
        };
        let tab = self.id;
        let narrowest: f32 = 320.0;
        let action = egui::Panel::right(egui::Id::unique(("options", tab)))
            .resizable(true)
            .default_size(narrowest.max(360.0))
            .min_size(narrowest)
            .max_size(440.0)
            .frame(
                egui::Frame::new()
                    .fill(ui::theme::chrome())
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| options::show(ui, state, tab))
            .inner;
        if let Some(options::Action::Close) = action {
            self.options_panel = None;
        }
    }
}
