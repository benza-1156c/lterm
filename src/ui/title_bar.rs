//! Top strip: sidebar toggle, active tab title and window controls.
//!
//! When the window is borderless (Wayland) this strip doubles as the drag
//! handle, and the window buttons talk to the compositor through
//! `ViewportCommand`.

use egui::{
    Color32, CornerRadius, PointerButton, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2, ViewportCommand,
};

use super::theme;

#[derive(Debug, Default)]
pub struct TitleBarAction {
    pub toggle_sidebar: bool,
    pub help: bool,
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
    title: &str,
    icon: Option<&egui::TextureHandle>,
    custom_frame: bool,
) -> TitleBarAction {
    if custom_frame {
        let drag = ui.interact(
            ui.max_rect(),
            ui.scope_id().with("titlebar-drag"),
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
        if menu_button(ui)
            .on_hover_text("Toggle sidebar (Ctrl+Shift+B)")
            .clicked()
        {
            action.toggle_sidebar = true;
        }

        if let Some(icon) = icon {
            ui.add(egui::Image::new(icon).fit_to_exact_size(Vec2::splat(16.0)));
        }
        ui.add_space(4.0);
        ui.label(RichText::new(title).color(theme::MUTED).size(12.0));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if custom_frame {
                if control_button(ui, ControlGlyph::Close, true).clicked() {
                    action.window = Some(WindowAction::Close);
                }
                if control_button(ui, ControlGlyph::Maximize, false).clicked() {
                    action.window = Some(WindowAction::ToggleMaximize);
                }
                if control_button(ui, ControlGlyph::Minimize, false).clicked() {
                    action.window = Some(WindowAction::Minimize);
                }
            }
            let help = ui.add(
                egui::Button::new(RichText::new("?").color(theme::MUTED))
                    .frame(false)
                    .min_size(Vec2::new(20.0, 24.0)),
            );
            if help.clicked() {
                action.help = true;
            }
        });
    });

    action
}

fn toggle_maximize(ui: &Ui) {
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    ui.ctx()
        .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

/// Hamburger button painted by hand (no font dependency).
fn menu_button(ui: &mut Ui) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme::TAB_HOVER_BG);
    }
    let color = if response.hovered() {
        theme::FG
    } else {
        theme::DIM_FG
    };
    let center = rect.center();
    for offset in [-4.0, 0.0, 4.0] {
        ui.painter().line_segment(
            [
                center + Vec2::new(-5.0, offset),
                center + Vec2::new(5.0, offset),
            ],
            Stroke::new(1.4, color),
        );
    }
    response
}

#[derive(Clone, Copy)]
enum ControlGlyph {
    Minimize,
    Maximize,
    Close,
}

fn control_button(ui: &mut Ui, glyph: ControlGlyph, danger: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 24.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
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
    let color = if danger && hovered {
        Color32::WHITE
    } else {
        theme::DIM_FG
    };
    let center = rect.center();
    let stroke = Stroke::new(1.2, color);
    match glyph {
        ControlGlyph::Minimize => {
            ui.painter().line_segment(
                [center + Vec2::new(-5.0, 0.0), center + Vec2::new(5.0, 0.0)],
                stroke,
            );
        }
        ControlGlyph::Maximize => {
            ui.painter().rect_stroke(
                Rect::from_center_size(center, Vec2::splat(8.0)),
                CornerRadius::ZERO,
                stroke,
                StrokeKind::Inside,
            );
        }
        ControlGlyph::Close => {
            ui.painter().line_segment(
                [center + Vec2::new(-4.0, -4.0), center + Vec2::new(4.0, 4.0)],
                stroke,
            );
            ui.painter().line_segment(
                [center + Vec2::new(-4.0, 4.0), center + Vec2::new(4.0, -4.0)],
                stroke,
            );
        }
    }
    response
}
