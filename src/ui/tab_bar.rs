//! Tab bar widget.

use egui::{Button, RichText, Ui};

use super::theme;

/// What the user did in the tab bar this frame.
#[derive(Debug, Default)]
pub struct TabBarAction {
    pub select: Option<usize>,
    pub close: Option<usize>,
    pub new: bool,
    pub help: bool,
}

pub struct TabInfo<'a> {
    pub title: &'a str,
    pub alive: bool,
}

pub fn show(ui: &mut Ui, tabs: &[TabInfo<'_>], active: usize) -> TabBarAction {
    let mut action = TabBarAction::default();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_space(2.0);

        for (index, tab) in tabs.iter().enumerate() {
            let selected = index == active;
            let title = truncate(tab.title, 28);

            let text_color = if !tab.alive {
                theme::MUTED
            } else if selected {
                theme::FG
            } else {
                theme::DIM_FG
            };

            let tab_response = ui.scope(|ui| {
                let widgets = &mut ui.style_mut().visuals.widgets;
                widgets.inactive.weak_bg_fill = theme::TAB_INACTIVE_BG;
                widgets.hovered.weak_bg_fill = theme::TAB_HOVER_BG;
                widgets.active.weak_bg_fill = theme::TAB_ACTIVE_BG;
                widgets.inactive.bg_stroke = egui::Stroke::NONE;
                widgets.hovered.bg_stroke = egui::Stroke::NONE;
                widgets.active.bg_stroke = egui::Stroke::NONE;
                let button = Button::new(RichText::new(format!(" {title} ")).color(text_color))
                    .corner_radius(6.0)
                    .min_size(egui::Vec2::new(0.0, 24.0));
                let button = if selected {
                    button.fill(theme::TAB_ACTIVE_BG)
                } else {
                    button
                };
                ui.add(button)
            });
            if selected {
                let rect = tab_response.response.rect;
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(rect.left() + 8.0, rect.bottom() - 2.0),
                        egui::Pos2::new(rect.right() - 8.0, rect.bottom() - 2.0),
                    ],
                    egui::Stroke::new(2.0, theme::ACCENT),
                );
            }
            let tab_response = tab_response.inner;
            if tab_response.clicked() {
                action.select = Some(index);
                tab_response.surrender_focus();
            }
            if tab_response.middle_clicked() {
                action.close = Some(index);
            }

            let show_close = selected || tab_response.hovered();
            let close_color = if show_close {
                theme::MUTED
            } else {
                egui::Color32::TRANSPARENT
            };
            let close = ui.add(
                Button::new(RichText::new("×").color(close_color))
                    .frame(false)
                    .min_size(egui::Vec2::new(14.0, 24.0)),
            );
            if close.clicked() && show_close {
                action.close = Some(index);
                close.surrender_focus();
            }

            ui.add_space(3.0);
        }

        let new = ui.add(
            Button::new(RichText::new("+").color(theme::DIM_FG))
                .frame(false)
                .min_size(egui::Vec2::new(24.0, 24.0)),
        );
        if new.clicked() {
            action.new = true;
            new.surrender_focus();
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let help = ui.add(
                Button::new(RichText::new("?").color(theme::MUTED))
                    .frame(false)
                    .min_size(egui::Vec2::new(20.0, 24.0)),
            );
            if help.clicked() {
                action.help = true;
                help.surrender_focus();
            }
        });
    });

    action
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let shortened: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{shortened}…")
    } else {
        shortened
    }
}
