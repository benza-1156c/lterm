//! Custom title bar: the tab strip plus window controls.
//!
//! Used when the window is borderless (Wayland): the whole strip is a drag
//! handle, double-click toggles maximize, and the window buttons talk to the
//! compositor through `ViewportCommand`.

use egui::{
    Align2, Button, Color32, CornerRadius, FontId, PointerButton, RichText, Sense, Ui, Vec2,
    ViewportCommand,
};

use super::{
    tab_bar::{self, TabBarAction, TabInfo},
    theme,
};

#[derive(Debug, Default)]
pub struct TitleBarAction {
    pub tab: TabBarAction,
    pub window: Option<WindowAction>,
}

#[derive(Debug, Clone, Copy)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
}

pub fn show(
    ui: &mut Ui,
    tabs: &[TabInfo<'_>],
    active: usize,
    custom_frame: bool,
) -> TitleBarAction {
    if custom_frame {
        let drag = ui.interact(
            ui.max_rect(),
            ui.id().with("titlebar-drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            toggle_maximize(ui);
        }
    }

    let mut action = TitleBarAction::default();

    ui.horizontal(|ui| {
        // Reserve the right side for the window controls.
        let controls_width = if custom_frame { 140.0 } else { 0.0 };
        let strip_width = (ui.available_width() - controls_width).max(120.0);

        ui.allocate_ui(Vec2::new(strip_width, 26.0), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("tab-strip")
                .max_height(26.0)
                .drag_to_scroll(false)
                .show(ui, |ui| {
                    action.tab = tab_bar::tabs(ui, tabs, active);
                });
        });

        if custom_frame {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if window_button(ui, "×", true).clicked() {
                    action.window = Some(WindowAction::Close);
                }
                if window_button(ui, "□", false).clicked() {
                    action.window = Some(WindowAction::ToggleMaximize);
                }
                if window_button(ui, "–", false).clicked() {
                    action.window = Some(WindowAction::Minimize);
                }
                let help = ui.add(
                    Button::new(RichText::new("?").color(theme::MUTED))
                        .frame(false)
                        .min_size(Vec2::new(20.0, 24.0)),
                );
                if help.clicked() {
                    action.tab.help = true;
                    help.surrender_focus();
                }
            });
        }
    });

    action
}

fn toggle_maximize(ui: &Ui) {
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    ui.ctx()
        .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

fn window_button(ui: &mut Ui, glyph: &str, danger: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 24.0), Sense::click());
    if response.hovered() {
        let background = if danger {
            Color32::from_rgb(0xb8, 0x3d, 0x42)
        } else {
            theme::TAB_HOVER_BG
        };
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(1.0, 1.0)),
            CornerRadius::same(4),
            background,
        );
    }
    let color = if danger && response.hovered() {
        Color32::WHITE
    } else {
        theme::DIM_FG
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(13.0),
        color,
    );
    response
}
