//! Terminal grid rendering, selection and viewport interaction.

use egui::{
    CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2,
    text::{LayoutJob, TextFormat},
};

use crate::term::{CursorShape, Snapshot};

use super::theme;

/// What the view wants the app to do after this frame.
#[derive(Debug, Default)]
pub struct ViewOutput {
    /// New grid size (columns, rows) if the viewport changed.
    pub size: Option<(usize, usize)>,
    /// Scrollback delta in lines (positive scrolls into history).
    pub scroll: i32,
}

/// Linear text selection in grid coordinates `(row, column)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: (usize, usize),
    pub head: (usize, usize),
}

impl Selection {
    /// Start and end ordered from top-left to bottom-right.
    pub fn normalized(&self) -> ((usize, usize), (usize, usize)) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }
}

pub fn show(
    ui: &mut Ui,
    snapshot: &Snapshot,
    font_size: f32,
    padding: f32,
    selection: &mut Option<Selection>,
) -> ViewOutput {
    let available = ui.available_size();
    let (cell_w, row_h) = theme::cell_size(ui.ctx(), font_size);

    let columns = (((available.x - padding * 2.0) / cell_w).floor() as usize).max(1);
    let rows = (((available.y - padding * 2.0) / row_h).floor() as usize).max(1);

    let (rect, response) = ui.allocate_exact_size(available, Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    let default_bg = theme::rgb(snapshot.default_bg);
    painter.rect_filled(rect, CornerRadius::ZERO, default_bg);

    let origin = rect.min + Vec2::splat(padding);

    // Mouse selection.
    if let Some(pos) = response.interact_pointer_pos() {
        let cell = cell_at(pos, origin, cell_w, row_h, columns, rows);
        if response.drag_started() {
            *selection = Some(Selection {
                anchor: cell,
                head: cell,
            });
        } else if response.dragged()
            && let Some(selection) = selection.as_mut()
        {
            selection.head = cell;
        }
    }
    if response.clicked() {
        *selection = None;
    }

    // Selection highlight.
    if let Some(selection) = selection.as_ref() {
        let ((start_row, start_col), (end_row, end_col)) = selection.normalized();
        let fill = theme::ACCENT.gamma_multiply(0.28);
        for row in start_row..=end_row.min(rows.saturating_sub(1)) {
            let from = if row == start_row { start_col } else { 0 };
            let to = if row == end_row { end_col } else { columns - 1 };
            if to < from {
                continue;
            }
            let x = origin.x + from as f32 * cell_w;
            let y = origin.y + row as f32 * row_h;
            let width = (to - from + 1) as f32 * cell_w;
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, row_h)),
                CornerRadius::ZERO,
                fill,
            );
        }
    }

    // Text and background runs.
    for (row, runs) in snapshot.lines.iter().enumerate() {
        let y = origin.y + row as f32 * row_h;
        for run in runs {
            if run.text.is_empty() {
                continue;
            }
            let x = origin.x + run.column as f32 * cell_w;
            let width = run.cells as f32 * cell_w;
            let fg = theme::rgb(run.style.fg);
            let bg = theme::rgb(run.style.bg);

            if bg != default_bg {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, row_h)),
                    CornerRadius::ZERO,
                    bg,
                );
            }

            let mut job = LayoutJob::default();
            job.wrap.max_width = f32::INFINITY;
            job.append(
                &run.text,
                0.0,
                TextFormat {
                    font_id: FontId::monospace(font_size),
                    color: fg,
                    ..Default::default()
                },
            );
            let galley = painter.layout_job(job);
            let text_y = y + ((row_h - galley.size().y) * 0.5).max(0.0);
            painter.galley(Pos2::new(x, text_y), galley, fg);

            if run.style.underline || run.style.strikeout {
                let line_y = if run.style.underline {
                    y + row_h - 1.5
                } else {
                    y + row_h * 0.5
                };
                painter.line_segment(
                    [Pos2::new(x, line_y), Pos2::new(x + width, line_y)],
                    Stroke::new(1.0, fg),
                );
            }
        }
    }

    // Cursor.
    if let Some(cursor) = snapshot.cursor {
        let x = origin.x + cursor.column as f32 * cell_w;
        let y = origin.y + cursor.row as f32 * row_h;
        let cell = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w, row_h));
        let color = theme::rgb(snapshot.default_fg);
        match cursor.shape {
            CursorShape::Block => {
                painter.rect_filled(cell, CornerRadius::ZERO, color.gamma_multiply(0.45));
            }
            CursorShape::Beam => {
                painter.rect_filled(
                    Rect::from_min_size(cell.min, Vec2::new(2.0, row_h)),
                    CornerRadius::ZERO,
                    color,
                );
            }
            CursorShape::Underline => {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y + row_h - 2.0), Vec2::new(cell_w, 2.0)),
                    CornerRadius::ZERO,
                    color,
                );
            }
        }
    }

    // Scrollback indicator.
    if snapshot.history_size > 0 {
        let track = Rect::from_min_max(
            Pos2::new(rect.right() - 7.0, origin.y),
            Pos2::new(rect.right() - 4.0, rect.bottom() - padding),
        );
        let visible = snapshot.rows as f32;
        let total = (snapshot.rows + snapshot.history_size) as f32;
        let thumb_height = (track.height() * visible / total)
            .max(18.0)
            .min(track.height());
        let progress = snapshot.display_offset as f32 / snapshot.history_size as f32;
        let thumb_y = track.bottom() - thumb_height - progress * (track.height() - thumb_height);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(track.left(), thumb_y),
                Vec2::new(track.width(), thumb_height),
            ),
            CornerRadius::ZERO,
            theme::MUTED.gamma_multiply(0.7),
        );
    }

    let mut output = ViewOutput::default();
    if columns != snapshot.columns || rows != snapshot.rows {
        output.size = Some((columns, rows));
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.5 {
            output.scroll = (scroll / row_h).round() as i32;
        }
    }
    output
}

/// Text covered by a selection, one line per grid row.
pub fn selected_text(snapshot: &Snapshot, selection: &Selection) -> String {
    let ((start_row, start_col), (end_row, end_col)) = selection.normalized();
    let end_row = end_row.min(snapshot.rows.saturating_sub(1));
    let mut result = String::new();

    for (row, runs) in snapshot
        .lines
        .iter()
        .enumerate()
        .take(end_row + 1)
        .skip(start_row)
    {
        let mut line = String::new();
        for run in runs {
            for (index, ch) in run.text.chars().enumerate() {
                let column = run.column + index;
                let after_start = row > start_row || column >= start_col;
                let before_end = row < end_row || column <= end_col;
                if after_start && before_end {
                    line.push(ch);
                }
            }
        }
        result.push_str(line.trim_end());
        if row != end_row {
            result.push('\n');
        }
    }
    result
}

fn cell_at(
    pos: Pos2,
    origin: Pos2,
    cell_w: f32,
    row_h: f32,
    columns: usize,
    rows: usize,
) -> (usize, usize) {
    let column = (((pos.x - origin.x) / cell_w).floor().max(0.0) as usize).min(columns - 1);
    let row = (((pos.y - origin.y) / row_h).floor().max(0.0) as usize).min(rows - 1);
    (row, column)
}
