//! Left sidebar: searchable tab list plus settings shortcuts.

use egui::{
    Align, Align2, Button, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense,
    TextEdit, Ui, Vec2,
};

use super::theme;

pub struct TabInfo<'a> {
    pub title: &'a str,
    pub cwd: Option<&'a str>,
    pub alive: bool,
}

#[derive(Debug, Default)]
pub struct SidebarAction {
    pub select: Option<usize>,
    pub close: Option<usize>,
    pub new: bool,
    pub open_shortcuts: bool,
    pub open_config: bool,
}

pub fn show(
    ui: &mut Ui,
    tabs: &[TabInfo<'_>],
    active: usize,
    filter: &mut String,
) -> SidebarAction {
    let mut action = SidebarAction::default();

    // Settings stay pinned to the bottom.
    egui::Panel::bottom("sidebar-settings")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 6)))
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("Settings").small().color(theme::MUTED));
            ui.add_space(2.0);
            if settings_item(ui, "?", "Shortcuts").clicked() {
                action.open_shortcuts = true;
            }
            if settings_item(ui, "</>", "settings.toml").clicked() {
                action.open_config = true;
            }
        });

    // Header: title + new tab.
    ui.horizontal(|ui| {
        ui.label(RichText::new("Tabs").small().color(theme::MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let new = ui.add(
                Button::new(RichText::new("+").color(theme::DIM_FG))
                    .frame(false)
                    .min_size(Vec2::new(22.0, 22.0)),
            );
            if new.clicked() {
                action.new = true;
            }
        });
    });

    // Search.
    ui.add(
        TextEdit::singleline(filter)
            .hint_text("Search tabs…")
            .font(FontId::proportional(12.0))
            .margin(Vec2::new(6.0, 4.0))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);

    // Tab list.
    egui::ScrollArea::vertical()
        .id_salt("tab-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, tab) in tabs.iter().enumerate() {
                if !filter.is_empty() && !matches_filter(tab, filter) {
                    continue;
                }
                let row = tab_row(ui, tab, index == active);
                if row.select {
                    action.select = Some(index);
                }
                if row.close {
                    action.close = Some(index);
                }
            }
        });

    action
}

struct RowAction {
    select: bool,
    close: bool,
}

fn tab_row(ui: &mut Ui, tab: &TabInfo<'_>, active: bool) -> RowAction {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let mut action = RowAction {
        select: response.clicked(),
        close: false,
    };

    let hovered = response.hovered();
    let background = if active {
        theme::TAB_ACTIVE_BG
    } else if hovered {
        theme::TAB_HOVER_BG
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(
        rect.shrink2(Vec2::new(0.0, 1.0)),
        CornerRadius::same(6),
        background,
    );

    if active {
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.left_top() + Vec2::new(0.0, 9.0),
                Vec2::new(2.0, rect.height() - 20.0),
            ),
            CornerRadius::ZERO,
            theme::ACCENT,
        );
    }

    ui.painter().text(
        rect.left_center() + Vec2::new(14.0, 0.0),
        Align2::CENTER_CENTER,
        ">_",
        FontId::monospace(11.0),
        if active { theme::ACCENT } else { theme::MUTED },
    );

    let text_left = rect.left() + 28.0;
    let text_right = rect.right() - 24.0;
    let title_color = if !tab.alive {
        theme::MUTED
    } else if active {
        theme::FG
    } else {
        theme::DIM_FG
    };
    let title = truncate(
        tab.title,
        ((text_right - text_left) / 7.0).max(4.0) as usize,
    );
    ui.painter().text(
        Pos2::new(text_left, rect.top() + 11.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        title_color,
    );
    if let Some(cwd) = tab.cwd {
        ui.painter().text(
            Pos2::new(text_left, rect.top() + 27.0),
            Align2::LEFT_CENTER,
            truncate_start(cwd, ((text_right - text_left) / 5.6).max(4.0) as usize),
            FontId::proportional(10.0),
            theme::MUTED,
        );
    }

    if active || hovered {
        let close_rect = Rect::from_center_size(
            rect.right_center() - Vec2::new(12.0, 0.0),
            Vec2::splat(16.0),
        );
        let close = ui.interact(close_rect, response.id.with("close"), Sense::click());
        if close.clicked() {
            action.close = true;
            action.select = false;
        }
        ui.painter().text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(13.0),
            if close.hovered() {
                theme::ERROR
            } else {
                theme::MUTED
            },
        );
    }

    action
}

fn settings_item(ui: &mut Ui, icon: &str, label: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), theme::TAB_HOVER_BG);
    }
    ui.painter().text(
        rect.left_center() + Vec2::new(12.0, 0.0),
        Align2::CENTER_CENTER,
        icon,
        FontId::monospace(10.0),
        theme::ACCENT,
    );
    ui.painter().text(
        rect.left_center() + Vec2::new(26.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        theme::DIM_FG,
    );
    response
}

fn matches_filter(tab: &TabInfo<'_>, filter: &str) -> bool {
    let needle = filter.to_lowercase();
    tab.title.to_lowercase().contains(&needle)
        || tab
            .cwd
            .is_some_and(|cwd| cwd.to_lowercase().contains(&needle))
}

fn truncate_start(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let tail: String = text
        .chars()
        .skip(count - max_chars.saturating_sub(1))
        .collect();
    format!("…{tail}")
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
