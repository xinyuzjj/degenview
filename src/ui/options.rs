//! 加密货币期权面板：Deribit 的 BTC / ETH 期权链，按到期日看 IV、PCR、Max Pain、GEX 和 25Δ Skew。

use crate::clock::now_ms;
use crate::service::notify::Notify;
use crate::service::options::{self, Asset, Snapshot};
use crate::ui::icons::{self, Icon};
use crate::ui::kit;
use crate::ui::theme;
use eframe::egui::{self, Align, Id, Layout, Ui, vec2};
use std::time::Duration;

const TOOLBAR_HEIGHT: f32 = 44.0;
const MARGIN: f32 = 16.0;
const BUTTON: f32 = 26.0;

/// 面板在两次打开之间保留的选择。
pub struct PanelState {
    pub asset: Asset,
    /// 选中的到期时间（毫秒）；`None` 时选持仓量最大的到期日。
    pub expiry: Option<i64>,
}

impl Default for PanelState {
    fn default() -> Self {
        Self {
            asset: Asset::Btc,
            expiry: None,
        }
    }
}

pub enum Action {
    Close,
}

pub fn show(ui: &mut Ui, state: &mut PanelState, tab: u64) -> Option<Action> {
    let mut action = None;
    ui.set_min_height(ui.available_height());
    header(ui, &mut action);
    kit::panel_divider(ui);
    asset_bar(ui, state, tab);
    kit::panel_divider(ui);

    let notify = Notify::from(ui.ctx());
    let view = options::view(state.asset, now_ms(), &notify);
    ui.ctx().request_repaint_after(Duration::from_secs(15));

    if let Some(snapshot) = view.snapshot.as_deref() {
        metrics(ui, state, snapshot);
        if let Some(error) = view.error.as_deref() {
            ui.add_space(8.0);
            ui.label(kit::text(
                format!("刷新失败，显示上次数据：{error}"),
                kit::size::CAPTION,
                kit::REGULAR,
                theme::text_tertiary(),
            ));
        }
    } else if let Some(error) = view.error.as_deref() {
        ui.add_space(16.0);
        ui.label(kit::text(
            error,
            kit::size::CALLOUT,
            kit::REGULAR,
            theme::text_secondary(),
        ));
    } else {
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(kit::text(
                "正在从 Deribit 拉取期权链…",
                kit::size::CALLOUT,
                kit::REGULAR,
                theme::text_secondary(),
            ));
        });
    }
    action
}

fn header(ui: &mut Ui, action: &mut Option<Action>) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, TOOLBAR_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(MARGIN);
            ui.label(kit::text(
                "加密期权",
                kit::size::HEADLINE,
                kit::SEMIBOLD,
                theme::text_primary(),
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                let close = icons::button(
                    ui,
                    Icon::Xmark,
                    BUTTON,
                    theme::text_secondary(),
                    "关闭加密期权",
                );
                if close.clicked() {
                    *action = Some(Action::Close);
                }
            });
        },
    );
}

fn asset_bar(ui: &mut Ui, state: &mut PanelState, tab: u64) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(MARGIN - 4.0);
        let mut asset = state.asset;
        kit::segmented(
            ui,
            Id::new(("options-asset", tab)),
            &[(Asset::Btc, "BTC"), (Asset::Eth, "ETH")],
            &mut asset,
        );
        if asset != state.asset {
            state.asset = asset;
            state.expiry = None;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(MARGIN - 4.0);
            ui.label(kit::text(
                "Deribit 公开数据",
                kit::size::CAPTION,
                kit::REGULAR,
                theme::text_tertiary(),
            ));
        });
    });
    ui.add_space(8.0);
}

fn metrics(ui: &mut Ui, state: &mut PanelState, snapshot: &Snapshot) {
    if snapshot.expiries.is_empty() {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(MARGIN - 4.0);
            ui.label(kit::text(
                "当前没有可用的期权合约。",
                kit::size::CALLOUT,
                kit::REGULAR,
                theme::text_secondary(),
            ));
        });
        return;
    }
    let index = state
        .expiry
        .and_then(|at| snapshot.expiries.iter().position(|e| e.at_ms == at))
        .unwrap_or_else(|| {
            snapshot
                .expiries
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.total_oi.partial_cmp(&b.total_oi).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(index, _)| index)
                .unwrap_or(0)
        });
    let expiry = &snapshot.expiries[index];
    let labels: Vec<String> = snapshot
        .expiries
        .iter()
        .map(|expiry| format!("{} · {:.0}天后", expiry.code, expiry.days))
        .collect();
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(MARGIN - 4.0);
        let width = (ui.available_width() - MARGIN).clamp(150.0, 280.0);
        if let Some(picked) = kit::menu_picker(ui, width, &labels, index, true) {
            state.expiry = Some(snapshot.expiries[picked].at_ms);
        }
    });
    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .id_salt(("options-panel", state.asset.code()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            kit::card_frame(false).show(ui, |ui| {
                ui.set_width(ui.available_width());
                metric_row(ui, "标的价", &format!("${:.2}", snapshot.spot), theme::text_primary());
                metric_row(
                    ui,
                    "ATM IV",
                    &expiry.atm_iv.map_or("—".to_owned(), |iv| format!("{iv:.1}%")),
                    theme::text_primary(),
                );
                metric_row(
                    ui,
                    "DVOL（1年分位）",
                    &match (snapshot.dvol, snapshot.dvol_percentile, snapshot.dvol_rank) {
                        (Some(dvol), Some(percentile), rank) => format!(
                            "{dvol:.1} · 分位 {percentile:.0}%{}",
                            rank.map_or(String::new(), |rank| format!(" · Rank {rank:.0}%"))
                        ),
                        _ => "—".to_owned(),
                    },
                    theme::text_primary(),
                );
                metric_row(
                    ui,
                    "Put/Call Ratio",
                    &match (expiry.pcr_volume, expiry.pcr_oi) {
                        (volume, oi) => match (volume, oi) {
                            (None, None) => "—".to_owned(),
                            _ => format!(
                                "成交 {} / 持仓 {}",
                                volume.map_or("—".to_owned(), |v| format!("{v:.2}")),
                                oi.map_or("—".to_owned(), |v| format!("{v:.2}"))
                            ),
                        },
                    },
                    theme::text_primary(),
                );
                metric_row(
                    ui,
                    "Max Pain",
                    &expiry.max_pain.map_or("—".to_owned(), |value| format!("${value:.0}")),
                    theme::text_primary(),
                );
                metric_row(
                    ui,
                    "GEX（每 1%）",
                    &expiry.gex_musd.map_or("—".to_owned(), |value| format!("{:+.1}M", value)),
                    theme::text_primary(),
                );
                metric_row(
                    ui,
                    "25Δ Skew（Put−Call）",
                    &expiry.skew_25d.map_or("—".to_owned(), |value| format!("{:+.1} vol", value)),
                    theme::text_primary(),
                );
            });
            ui.add_space(8.0);
            note(ui, "数据来自 Deribit 公开期权链接口，约每分钟刷新。");
            note(ui, "GEX 按看涨正、看跌负的做市商 Gamma 估算，单位为每 1% 波动的美元敞口；Max Pain、PCR 按持仓量计算。");
            ui.add_space(8.0);
        });
}

fn metric_row(ui: &mut Ui, label: &str, value: &str, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(kit::text(
            label,
            kit::size::CALLOUT,
            kit::REGULAR,
            theme::text_secondary(),
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(kit::text(value, kit::size::BODY, kit::SEMIBOLD, color));
        });
    });
    ui.add_space(2.0);
}

fn note(ui: &mut Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(MARGIN - 4.0);
        ui.label(kit::text(
            text,
            kit::size::CAPTION,
            kit::REGULAR,
            theme::text_tertiary(),
        ));
    });
}
