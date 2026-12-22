//! Thin wrapper around `alacritty_terminal`'s emulator.
//!
//! Responsibilities:
//! * own the [`Term`] grid + the VTE parser,
//! * feed raw PTY bytes into it,
//! * expose an immutable [`Snapshot`] tailored for rendering,
//! * forward terminal events (titles, PTY replies) through a channel.

use std::sync::mpsc::Sender;

use alacritty_terminal::{
    event::{Event, EventListener},
    grid::{Dimensions, Scroll},
    index::{Column, Line},
    term::{Config as TermConfig, Term, TermMode, cell::Flags},
    vte::ansi::{
        Color, CursorShape as VteCursorShape, NamedColor, Processor, Rgb as VteRgb, StdSyncHandler,
    },
};

use super::{Rgb, TermEvent};

/// ANSI palette used when the terminal colors are not explicitly configured.
const ANSI: [Rgb; 16] = [
    Rgb::new(0x00, 0x00, 0x00),
    Rgb::new(0xcd, 0x00, 0x00),
    Rgb::new(0x00, 0xcd, 0x00),
    Rgb::new(0xcd, 0xcd, 0x00),
    Rgb::new(0x00, 0x00, 0xee),
    Rgb::new(0xcd, 0x00, 0xcd),
    Rgb::new(0x00, 0xcd, 0xcd),
    Rgb::new(0xe5, 0xe5, 0xe5),
    Rgb::new(0x7f, 0x7f, 0x7f),
    Rgb::new(0xff, 0x00, 0x00),
    Rgb::new(0x00, 0xff, 0x00),
    Rgb::new(0xff, 0xff, 0x00),
    Rgb::new(0x5c, 0x5c, 0xff),
    Rgb::new(0xff, 0x00, 0xff),
    Rgb::new(0x00, 0xff, 0xff),
    Rgb::new(0xff, 0xff, 0xff),
];

pub const DEFAULT_FG: Rgb = Rgb::new(0xd8, 0xde, 0xe9);
pub const DEFAULT_BG: Rgb = Rgb::new(0x1a, 0x1c, 0x20);

/// Grid dimensions passed to the emulator.
#[derive(Debug, Clone, Copy)]
struct TermSize {
    columns: usize,
    screen_lines: usize,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

/// Receives emulator events and forwards them to the app.
#[derive(Debug, Clone)]
struct EventProxy {
    tx: Sender<TermEvent>,
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        let message = match event {
            Event::Title(title) => TermEvent::Title(title),
            Event::ResetTitle => TermEvent::Title(String::new()),
            Event::PtyWrite(text) => TermEvent::PtyWrite(text),
            Event::Wakeup => TermEvent::Wakeup,
            Event::Exit => TermEvent::Exit,
            _ => return,
        };
        let _ = self.tx.send(message);
    }
}

/// Terminal emulator: parser + grid.
pub struct Emulator {
    term: Term<EventProxy>,
    processor: Processor<StdSyncHandler>,
    size: TermSize,
}

impl Emulator {
    pub fn new(
        columns: usize,
        screen_lines: usize,
        scrollback: usize,
        tx: Sender<TermEvent>,
    ) -> Self {
        let columns = columns.max(1);
        let screen_lines = screen_lines.max(1);
        let size = TermSize {
            columns,
            screen_lines,
        };
        let config = TermConfig {
            scrolling_history: scrollback,
            ..TermConfig::default()
        };
        let term = Term::new(config, &size, EventProxy { tx });

        Self {
            term,
            processor: Processor::new(),
            size,
        }
    }

    pub fn rows(&self) -> usize {
        self.size.screen_lines
    }

    /// Parse a chunk of PTY output into the grid.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.processor.advance(&mut self.term, bytes);
    }

    pub fn resize(&mut self, columns: usize, screen_lines: usize) {
        let columns = columns.max(1);
        let screen_lines = screen_lines.max(1);
        if columns == self.size.columns && screen_lines == self.size.screen_lines {
            return;
        }
        self.size = TermSize {
            columns,
            screen_lines,
        };
        self.term.resize(self.size);
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    /// Scroll the viewport through the scrollback history.
    pub fn scroll_display(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Build the data needed to render one frame.
    pub fn snapshot(&self) -> Snapshot {
        let history_size = (-self.term.grid().topmost_line().0).max(0) as usize;
        let content = self.term.renderable_content();
        let colors = content.colors;
        let default_fg = resolve(Color::Named(NamedColor::Foreground), colors);
        let default_bg = resolve(Color::Named(NamedColor::Background), colors);

        let rows = self.size.screen_lines;
        let columns = self.size.columns;
        let mut lines: Vec<Vec<Run>> = vec![Vec::new(); rows];

        for indexed in content.display_iter {
            let row = indexed.point.line.0;
            if row < 0 || row as usize >= rows {
                continue;
            }
            let row = row as usize;
            let column = indexed.point.column.0;
            if column >= columns {
                continue;
            }

            let cell = indexed.cell;
            let flags = cell.flags;

            let mut fg = resolve(cell.fg, colors);
            let mut bg = resolve(cell.bg, colors);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }

            let mut text = String::new();
            let mut ch = cell.c;
            if flags.contains(Flags::HIDDEN) {
                ch = ' ';
                fg = bg;
            } else if ch.is_control() {
                ch = ' ';
            }
            text.push(ch);
            if let Some(zerowidth) = cell.zerowidth() {
                text.extend(zerowidth.iter().filter(|c| !c.is_control()));
            }

            let style = RunStyle {
                fg,
                bg,
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.intersects(Flags::ALL_UNDERLINES),
                strikeout: flags.contains(Flags::STRIKEOUT),
            };

            match lines[row].last_mut() {
                Some(last) if last.style == style && last.column + last.cells == column => {
                    last.text.push_str(&text);
                    last.cells += 1;
                }
                _ => lines[row].push(Run {
                    column,
                    cells: 1,
                    text,
                    style,
                }),
            }
        }

        let cursor = content.cursor;
        let cursor_row = cursor.point.line.0;
        let cursor = match cursor.shape {
            VteCursorShape::Hidden => None,
            _shape if cursor_row < 0 || cursor_row as usize >= rows => None,
            _shape if content.display_offset != 0 => None,
            shape => Some(CursorInfo {
                row: cursor_row as usize,
                column: cursor.point.column.0.min(columns.saturating_sub(1)),
                shape: match shape {
                    VteCursorShape::Block | VteCursorShape::HollowBlock => CursorShape::Block,
                    VteCursorShape::Beam => CursorShape::Beam,
                    VteCursorShape::Underline => CursorShape::Underline,
                    _ => CursorShape::Block,
                },
            }),
        };

        Snapshot {
            columns,
            rows,
            lines,
            cursor,
            default_fg,
            default_bg,
            display_offset: content.display_offset,
            history_size,
        }
    }

    /// Plain text of the visible screen.
    pub fn screen_text(&self) -> String {
        let snapshot = self.snapshot();
        let mut out = String::new();
        for runs in &snapshot.lines {
            let mut line = String::new();
            for run in runs {
                line.push_str(&run.text);
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out.trim_end_matches('\n').to_string()
    }

    /// Plain-text dump of the scrollback history (oldest first).
    ///
    /// Used by the session persistence layer. Text is sanitized so that it can
    /// safely be replayed into a fresh emulator on restore.
    pub fn dump_scrollback(&self, max_lines: usize) -> Vec<String> {
        let grid = self.term.grid();
        let history = (-grid.topmost_line().0).max(0) as usize;
        let screen = self.size.screen_lines as i32;

        let mut lines: Vec<String> = Vec::new();
        // Rows that were soft-wrapped are rejoined into one logical line so the
        // text can be re-wrapped at a different width when it is restored.
        let mut pending = String::new();
        for line in -(history as i32)..screen {
            let row = &grid[Line(line)];
            let mut text = String::new();
            for column in 0..self.size.columns {
                let cell = &row[Column(column)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                let ch = if cell.c.is_control() { ' ' } else { cell.c };
                text.push(ch);
            }
            let wrapped = row[Column(self.size.columns - 1)]
                .flags
                .contains(Flags::WRAPLINE);
            pending.push_str(text.trim_end());
            if !wrapped && !pending.is_empty() {
                lines.push(std::mem::take(&mut pending));
            }
        }
        if !pending.is_empty() {
            lines.push(pending);
        }

        if lines.len() > max_lines {
            lines.drain(..lines.len() - max_lines);
        }
        lines
    }
}

/// Renderable snapshot of the grid.
pub struct Snapshot {
    pub columns: usize,
    pub rows: usize,
    pub lines: Vec<Vec<Run>>,
    pub cursor: Option<CursorInfo>,
    pub default_fg: Rgb,
    pub default_bg: Rgb,
    /// How many lines the viewport is scrolled up into history.
    pub display_offset: usize,
    /// Total scrollback lines available above the screen.
    pub history_size: usize,
}

/// A horizontal run of cells sharing the same style.
#[derive(Debug, Clone)]
pub struct Run {
    pub column: usize,
    /// Number of grid cells covered by `text` (wide chars count as 2).
    pub cells: usize,
    pub text: String,
    pub style: RunStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunStyle {
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct CursorInfo {
    pub row: usize,
    pub column: usize,
    pub shape: CursorShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Beam,
    Underline,
}

fn resolve(color: Color, colors: &alacritty_terminal::term::color::Colors) -> Rgb {
    match color {
        Color::Spec(VteRgb { r, g, b }) => Rgb::new(r, g, b),
        Color::Indexed(index) => colors[index as usize]
            .map(|VteRgb { r, g, b }| Rgb::new(r, g, b))
            .unwrap_or_else(|| indexed_color(index)),
        Color::Named(named) => colors[named]
            .map(|VteRgb { r, g, b }| Rgb::new(r, g, b))
            .unwrap_or_else(|| named_color(named)),
    }
}

fn named_color(named: NamedColor) -> Rgb {
    let index = named as usize;
    if index < 16 {
        return ANSI[index];
    }
    match named {
        NamedColor::Foreground | NamedColor::BrightForeground => DEFAULT_FG,
        NamedColor::Background => DEFAULT_BG,
        NamedColor::Cursor => DEFAULT_FG,
        NamedColor::DimForeground => dim(DEFAULT_FG),
        NamedColor::DimBlack => dim(ANSI[0]),
        NamedColor::DimRed => dim(ANSI[1]),
        NamedColor::DimGreen => dim(ANSI[2]),
        NamedColor::DimYellow => dim(ANSI[3]),
        NamedColor::DimBlue => dim(ANSI[4]),
        NamedColor::DimMagenta => dim(ANSI[5]),
        NamedColor::DimCyan => dim(ANSI[6]),
        NamedColor::DimWhite => dim(ANSI[7]),
        _ => DEFAULT_FG,
    }
}

fn dim(color: Rgb) -> Rgb {
    Rgb::new(
        (color.r as u16 * 2 / 3) as u8,
        (color.g as u16 * 2 / 3) as u8,
        (color.b as u16 * 2 / 3) as u8,
    )
}

fn indexed_color(index: u8) -> Rgb {
    match index {
        0..=15 => ANSI[index as usize],
        16..=231 => {
            let i = index as u32 - 16;
            let r = i / 36;
            let g = (i % 36) / 6;
            let b = i % 6;
            let level = |v: u32| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            Rgb::new(level(r), level(g), level(b))
        }
        _ => {
            let v = (8 + (index as u32 - 232) * 10) as u8;
            Rgb::new(v, v, v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feeds_output_and_keeps_scrollback() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut emulator = Emulator::new(20, 5, 100, tx);
        for i in 0..12 {
            emulator.feed(format!("line {i}\r\n").as_bytes());
        }

        let snapshot = emulator.snapshot();
        assert_eq!(snapshot.rows, 5);
        assert_eq!(snapshot.columns, 20);
        assert!(snapshot.cursor.is_some());

        let scrollback = emulator.dump_scrollback(100);
        assert!(scrollback.iter().any(|line| line == "line 3"));
        assert!(scrollback.iter().all(|line| !line.contains('\x1b')));
    }

    #[test]
    fn restore_replays_saved_scrollback() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut emulator = Emulator::new(20, 4, 100, tx);
        let saved = ["old output 1", "old output 2"];
        let text = saved
            .iter()
            .map(|line| format!("{line}\r\n"))
            .collect::<String>();
        emulator.feed(text.as_bytes());
        emulator.feed(b"fresh prompt $ ");

        let scrollback = emulator.dump_scrollback(100);
        assert!(scrollback.iter().any(|line| line == "old output 1"));
        assert!(scrollback.iter().any(|line| line.contains("fresh prompt")));
    }
}
