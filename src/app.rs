//! Application state: tabs, event pumping, shortcuts, autosave.

use std::{
    path::PathBuf,
    sync::{Arc, mpsc::Receiver},
    time::{Duration, Instant},
};

use eframe::{
    CreationContext,
    egui::{self, Context, Key, RichText, ViewportCommand},
};

use crate::{
    config::Config,
    control::{self, ControlRequest, ControlResponse, tools},
    session::{SessionState, TabState},
    term::{Emulator, OutputSink, PtySession, TermEvent, Waker, keys},
    ui::{
        sidebar, terminal_view, theme,
        title_bar::{self, WindowAction},
    },
};

const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(5);
const DEFAULT_GRID: (usize, usize) = (100, 30);

struct Tab {
    title: String,
    pty: PtySession,
    emulator: Emulator,
    output_rx: Receiver<Vec<u8>>,
    term_rx: Receiver<TermEvent>,
    selection: Option<terminal_view::Selection>,
    dead: bool,
}

pub struct App {
    config: Config,
    waker: Waker,
    tabs: Vec<Tab>,
    active: usize,
    grid_size: (usize, usize),
    last_save: Instant,
    notice: Option<String>,
    show_help: bool,
    custom_frame: bool,
    window_title: String,
    sidebar_open: bool,
    tab_filter: String,
    control_rx: Option<Receiver<control::server::Incoming>>,
    owns_control_socket: bool,
    icon: Option<egui::TextureHandle>,
}

impl App {
    pub fn new(
        cc: &CreationContext<'_>,
        config: Config,
        session: SessionState,
        custom_frame: bool,
    ) -> Self {
        theme::install_fonts(&cc.egui_ctx, &config);
        theme::apply_visuals(&cc.egui_ctx);

        let ctx = cc.egui_ctx.clone();
        let waker: Waker = Arc::new(move || ctx.request_repaint());

        let (control_rx, owns_control_socket) = match control::server::spawn(Arc::clone(&waker)) {
            Ok(Some(rx)) => (Some(rx), true),
            Ok(None) => (None, false),
            Err(err) => {
                // Another instance may legitimately own the socket.
                if err.kind() != std::io::ErrorKind::AddrInUse {
                    eprintln!("lterm: control channel disabled: {err}");
                }
                (None, false)
            }
        };

        let mut app = Self {
            config,
            waker,
            tabs: Vec::new(),
            active: 0,
            grid_size: DEFAULT_GRID,
            last_save: Instant::now(),
            notice: None,
            show_help: false,
            custom_frame,
            window_title: "lterm".to_owned(),
            sidebar_open: session.sidebar_open.unwrap_or(true),
            tab_filter: String::new(),
            control_rx,
            owns_control_socket,
            icon: load_icon_texture(&cc.egui_ctx),
        };

        for tab in session.tabs {
            app.restore_tab(tab);
        }
        if app.tabs.is_empty() {
            app.open_tab(None, None);
        } else {
            app.active = session.active_tab.min(app.tabs.len() - 1);
        }
        app
    }

    fn restore_tab(&mut self, tab: TabState) {
        let title = (!tab.title.is_empty()).then_some(tab.title);
        self.open_tab_inner(tab.cwd, title, &tab.scrollback);
    }

    fn open_tab(&mut self, cwd: Option<PathBuf>, title: Option<String>) -> Option<usize> {
        self.open_tab_inner(cwd, title, &[])
    }

    /// Create a tab: emulator first (so saved scrollback is replayed before
    /// the shell prompt), then the PTY.
    fn open_tab_inner(
        &mut self,
        cwd: Option<PathBuf>,
        title: Option<String>,
        scrollback: &[String],
    ) -> Option<usize> {
        let (cols, rows) = self.grid_size;
        let (term_tx, term_rx) = std::sync::mpsc::channel();
        let mut emulator = Emulator::new(cols, rows, self.config.scrollback, term_tx);

        if !scrollback.is_empty() {
            let mut text = String::new();
            for line in scrollback {
                let clean: String = line.chars().filter(|c| !c.is_control()).collect();
                text.push_str(&clean);
                text.push_str("\r\n");
            }
            emulator.feed(text.as_bytes());
        }

        let (sink, output_rx) = OutputSink::new(Arc::clone(&self.waker));
        match PtySession::spawn(
            &self.config.shell(),
            cwd.as_deref(),
            cols as u16,
            rows as u16,
            sink,
        ) {
            Ok(pty) => {
                let title = title.unwrap_or_else(|| {
                    std::path::Path::new(&self.config.shell())
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "shell".to_owned())
                });
                self.tabs.push(Tab {
                    title,
                    pty,
                    emulator,
                    output_rx,
                    term_rx,
                    selection: None,
                    dead: false,
                });
                self.active = self.tabs.len() - 1;
                Some(self.active)
            }
            Err(err) => {
                self.notice = Some(format!("cannot start shell: {err}"));
                None
            }
        }
    }

    fn close_tab(&mut self, index: usize, ctx: &Context) {
        if index >= self.tabs.len() {
            return;
        }
        let mut tab = self.tabs.remove(index);
        tab.pty.kill();

        if self.tabs.is_empty() {
            self.active = 0;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if index < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
    }

    /// Drain PTY output and emulator events for every tab.
    fn pump_tabs(&mut self) {
        for tab in &mut self.tabs {
            while let Ok(bytes) = tab.output_rx.try_recv() {
                tab.emulator.feed(&bytes);
            }
            while let Ok(event) = tab.term_rx.try_recv() {
                match event {
                    TermEvent::Title(title) => {
                        if !title.is_empty() {
                            tab.title = title;
                        }
                    }
                    TermEvent::PtyWrite(text) => {
                        let _ = tab.pty.write(text.as_bytes());
                    }
                    TermEvent::Exit => tab.dead = true,
                    TermEvent::Wakeup => {}
                }
            }
            if tab.pty.exited() {
                tab.dead = true;
            }
        }
    }

    fn take_shortcuts(&mut self, ctx: &Context) -> Vec<Shortcut> {
        ctx.input_mut(|input| {
            let mut shortcuts = Vec::new();
            input.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let ctrl = modifiers.ctrl;
                let shift = modifiers.shift;
                let shortcut = match key {
                    Key::F1 => Some(Shortcut::ToggleHelp),
                    Key::B if ctrl && shift => Some(Shortcut::ToggleSidebar),
                    Key::T if ctrl && shift => Some(Shortcut::NewTab),
                    Key::W if ctrl && shift => Some(Shortcut::CloseTab),
                    Key::C if ctrl && shift => Some(Shortcut::CopySelection),
                    Key::Tab if ctrl && shift => Some(Shortcut::PrevTab),
                    Key::Tab if ctrl => Some(Shortcut::NextTab),
                    Key::PageUp if ctrl => Some(Shortcut::PrevTab),
                    Key::PageDown if ctrl => Some(Shortcut::NextTab),
                    Key::PageUp if shift => Some(Shortcut::ScrollUp),
                    Key::PageDown if shift => Some(Shortcut::ScrollDown),
                    _ => None,
                };
                match shortcut {
                    Some(shortcut) => {
                        shortcuts.push(shortcut);
                        false
                    }
                    None => true,
                }
            });
            shortcuts
        })
    }

    fn apply_shortcuts(&mut self, ctx: &Context, shortcuts: Vec<Shortcut>) {
        for shortcut in shortcuts {
            match shortcut {
                Shortcut::NewTab => {
                    let cwd = self.tabs.get(self.active).and_then(|tab| tab.pty.cwd());
                    self.open_tab(cwd, None);
                }
                Shortcut::CloseTab => self.close_tab(self.active, ctx),
                Shortcut::ToggleHelp => self.show_help = !self.show_help,
                Shortcut::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
                Shortcut::CopySelection => {
                    if let Some(tab) = self.tabs.get(self.active)
                        && let Some(selection) = tab.selection
                        && let text =
                            terminal_view::selected_text(&tab.emulator.snapshot(), &selection)
                        && !text.is_empty()
                    {
                        ctx.copy_text(text);
                    }
                }
                Shortcut::NextTab if !self.tabs.is_empty() => {
                    self.active = (self.active + 1) % self.tabs.len();
                }
                Shortcut::PrevTab if !self.tabs.is_empty() => {
                    self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
                }
                Shortcut::ScrollUp => {
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        let page = tab.emulator.rows() as i32;
                        tab.emulator.scroll_display(page);
                    }
                }
                Shortcut::ScrollDown => {
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        let page = tab.emulator.rows() as i32;
                        tab.emulator.scroll_display(-page);
                    }
                }
                _ => {}
            }
        }
    }

    fn title_bar_ui(&mut self, ui: &mut egui::Ui) {
        let title = self
            .tabs
            .get(self.active)
            .map(|tab| tab.title.clone())
            .unwrap_or_else(|| "lterm".to_owned());
        let action = title_bar::show(ui, &title, self.icon.as_ref(), self.custom_frame);

        if action.toggle_sidebar {
            self.sidebar_open = !self.sidebar_open;
        }
        if action.help {
            self.show_help = true;
        }
        match action.window {
            Some(WindowAction::Minimize) => {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            Some(WindowAction::ToggleMaximize) => {
                let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            Some(WindowAction::Close) => {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            None => {}
        }
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui) {
        let action = {
            let cwds: Vec<Option<String>> = self
                .tabs
                .iter()
                .map(|tab| tab.pty.cwd().map(display_path))
                .collect();
            let tabs: Vec<sidebar::TabInfo<'_>> = self
                .tabs
                .iter()
                .zip(&cwds)
                .map(|(tab, cwd)| sidebar::TabInfo {
                    title: &tab.title,
                    cwd: cwd.as_deref(),
                    alive: !tab.dead,
                })
                .collect();
            sidebar::show(ui, &tabs, self.active, &mut self.tab_filter)
        };

        if let Some(index) = action.select {
            self.active = index;
        }
        if action.new {
            let cwd = self.tabs.get(self.active).and_then(|tab| tab.pty.cwd());
            self.open_tab(cwd, None);
        }
        if let Some(index) = action.close {
            self.close_tab(index, ui.ctx());
        }
        if action.open_shortcuts {
            self.show_help = true;
        }
        if action.open_config {
            self.open_path_in_editor(crate::config::Config::path(), "settings.toml");
        }
    }

    /// Open `path` in `$EDITOR` inside a new tab (used by the sidebar links).
    fn open_path_in_editor(&mut self, path: PathBuf, title: &str) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".to_owned());
        let cwd = path.parent().map(PathBuf::from);
        if let Some(index) = self.open_tab(cwd, Some(title.to_owned())) {
            let command = format!("{editor} {}\r", shell_quote(&path.to_string_lossy()));
            if let Some(tab) = self.tabs.get_mut(index) {
                let _ = tab.pty.write(command.as_bytes());
            }
        }
    }

    /// Execute one request coming from the MCP bridge.
    fn handle_control(&mut self, ctx: &Context, request: ControlRequest) -> ControlResponse {
        let params = &request.params;
        match request.method.as_str() {
            tools::LIST_TABS => ControlResponse::ok(serde_json::json!(
                self.tabs
                    .iter()
                    .enumerate()
                    .map(|(index, tab)| serde_json::json!({
                        "index": index,
                        "title": tab.title,
                        "cwd": tab.pty.cwd(),
                        "active": index == self.active,
                        "dead": tab.dead,
                    }))
                    .collect::<Vec<_>>()
            )),
            tools::NEW_TAB => {
                let cwd = params
                    .get("cwd")
                    .and_then(|value| value.as_str())
                    .map(PathBuf::from)
                    .or_else(|| self.tabs.get(self.active).and_then(|tab| tab.pty.cwd()));
                let title = params
                    .get("title")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned);
                match self.open_tab(cwd, title) {
                    Some(index) => ControlResponse::ok(serde_json::json!({ "index": index })),
                    None => ControlResponse::error(
                        self.notice
                            .clone()
                            .unwrap_or_else(|| "failed to open tab".to_owned()),
                    ),
                }
            }
            tools::CLOSE_TAB => match self.tab_index(params.get("index")) {
                Some(index) => {
                    self.close_tab(index, ctx);
                    ControlResponse::ok(serde_json::json!({ "closed": index }))
                }
                None => ControlResponse::error("invalid tab index"),
            },
            tools::FOCUS_TAB => match self.tab_index(params.get("index")) {
                Some(index) => {
                    self.active = index;
                    ControlResponse::ok(serde_json::json!({ "active": index }))
                }
                None => ControlResponse::error("invalid tab index"),
            },
            tools::SEND_TEXT | tools::RUN_COMMAND => {
                let run = request.method == tools::RUN_COMMAND;
                let key = if run { "command" } else { "text" };
                let Some(text) = params.get(key).and_then(|value| value.as_str()) else {
                    return ControlResponse::error(format!("missing string parameter '{key}'"));
                };
                let Some(index) = self.tab_index(params.get("tab")) else {
                    return ControlResponse::error("invalid tab index");
                };
                let mut payload = text.to_owned();
                if run {
                    payload.push('\r');
                }
                let Some(tab) = self.tabs.get_mut(index) else {
                    return ControlResponse::error("invalid tab index");
                };
                match tab.pty.write(payload.as_bytes()) {
                    Ok(()) => {
                        tab.emulator.scroll_to_bottom();
                        ControlResponse::ok(serde_json::json!({
                            "tab": index,
                            "bytes": payload.len(),
                        }))
                    }
                    Err(err) => ControlResponse::error(format!("write failed: {err}")),
                }
            }
            tools::READ_SCREEN => match self.tab_index(params.get("tab")) {
                Some(index) => ControlResponse::ok(serde_json::Value::String(
                    self.tabs[index].emulator.screen_text(),
                )),
                None => ControlResponse::error("invalid tab index"),
            },
            tools::READ_SCROLLBACK => {
                let lines = params
                    .get("lines")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(200)
                    .min(10_000) as usize;
                match self.tab_index(params.get("tab")) {
                    Some(index) => ControlResponse::ok(serde_json::json!(
                        self.tabs[index].emulator.dump_scrollback(lines)
                    )),
                    None => ControlResponse::error("invalid tab index"),
                }
            }
            other => ControlResponse::error(format!("unknown method: {other}")),
        }
    }

    /// Borderless windows have no resize handles, so provide our own edge
    /// and corner hit zones that ask the compositor to start a resize.
    fn edge_resize(&self, ui: &mut egui::Ui) {
        if !self.custom_frame {
            return;
        }
        let ctx = ui.ctx();
        let Some(pos) = ctx.pointer_latest_pos() else {
            return;
        };
        let rect = ctx.content_rect();
        const EDGE: f32 = 6.0;

        let west = pos.x <= rect.left() + EDGE;
        let east = pos.x >= rect.right() - EDGE;
        let north = pos.y <= rect.top() + EDGE;
        let south = pos.y >= rect.bottom() - EDGE;

        use egui::{CursorIcon, ResizeDirection as D};
        let (direction, cursor) = match (west, east, north, south) {
            (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNwSe),
            (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNeSw),
            (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeNeSw),
            (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeNwSe),
            (true, _, _, _) => (D::West, CursorIcon::ResizeHorizontal),
            (_, true, _, _) => (D::East, CursorIcon::ResizeHorizontal),
            (_, _, true, _) => (D::North, CursorIcon::ResizeVertical),
            (_, _, _, true) => (D::South, CursorIcon::ResizeVertical),
            _ => return,
        };

        ctx.set_cursor_icon(cursor);

        let corner = egui::Vec2::splat(EDGE);
        let strip = match direction {
            D::West => egui::Rect::from_min_size(rect.left_top(), egui::vec2(EDGE, rect.height())),
            D::East => egui::Rect::from_min_max(
                egui::pos2(rect.right() - EDGE, rect.top()),
                rect.right_bottom(),
            ),
            D::North => egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width(), EDGE)),
            D::South => egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - EDGE),
                rect.right_bottom(),
            ),
            D::NorthWest => egui::Rect::from_min_size(rect.left_top(), corner),
            D::NorthEast => {
                egui::Rect::from_min_size(egui::pos2(rect.right() - EDGE, rect.top()), corner)
            }
            D::SouthWest => {
                egui::Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - EDGE), corner)
            }
            D::SouthEast => egui::Rect::from_min_size(
                egui::pos2(rect.right() - EDGE, rect.bottom() - EDGE),
                corner,
            ),
        };

        let response = ui.interact(
            strip,
            ui.scope_id().with("lterm-resize-edge"),
            egui::Sense::click_and_drag(),
        );
        if response.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }

    /// Resolve an optional tab index: `None` means the active tab.
    fn tab_index(&self, value: Option<&serde_json::Value>) -> Option<usize> {
        match value {
            None => (!self.tabs.is_empty()).then_some(self.active),
            Some(value) => value
                .as_u64()
                .map(|index| index as usize)
                .filter(|index| *index < self.tabs.len()),
        }
    }

    fn save_session(&mut self, ctx: &Context) {
        let tabs: Vec<TabState> = self
            .tabs
            .iter()
            .map(|tab| TabState {
                title: tab.title.clone(),
                cwd: tab.pty.cwd(),
                scrollback: tab
                    .emulator
                    .dump_scrollback(self.config.scrollback_restore_lines),
            })
            .collect();

        let window_size = ctx
            .input(|i| {
                i.viewport()
                    .inner_rect
                    .map(|rect| [rect.width(), rect.height()])
            })
            .or_else(|| {
                let rect = ctx.content_rect();
                Some([rect.width(), rect.height()])
            });

        let state = SessionState {
            window_size,
            active_tab: self.active,
            tabs,
            sidebar_open: Some(self.sidebar_open),
        };
        if let Err(err) = state.save() {
            self.notice = Some(format!("session save failed: {err}"));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;

        self.pump_tabs();
        if let Some(rx) = self.control_rx.take() {
            while let Ok(incoming) = rx.try_recv() {
                let response = self.handle_control(ctx, incoming.request);
                let _ = incoming.reply.send(response);
            }
            self.control_rx = Some(rx);
        }
        let shortcuts = self.take_shortcuts(ctx);
        self.apply_shortcuts(ctx, shortcuts);

        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_session(ctx);
        }

        let title = match self.tabs.get(self.active) {
            Some(tab) => format!("{} - lterm", tab.title),
            None => "lterm".to_owned(),
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }

        egui::Panel::top("title-bar")
            .frame(
                egui::Frame::NONE
                    .fill(theme::TAB_BAR_BG)
                    .inner_margin(egui::Margin::symmetric(6, 4)),
            )
            .show(ui, |ui| self.title_bar_ui(ui));

        if self.sidebar_open {
            egui::Panel::left("tabs-sidebar")
                .resizable(true)
                .default_size(230.0)
                .min_size(170.0)
                .max_size(380.0)
                .frame(
                    egui::Frame::NONE
                        .fill(theme::TAB_BAR_BG)
                        .inner_margin(egui::Margin::symmetric(8, 6)),
                )
                .show(ui, |ui| self.sidebar_ui(ui));
        }

        if let Some(notice) = self.notice.clone() {
            egui::Panel::bottom("notice")
                .frame(egui::Frame::NONE.fill(theme::TAB_BAR_BG).inner_margin(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&notice).color(theme::ERROR).small());
                        if ui.small_button("dismiss").clicked() {
                            self.notice = None;
                        }
                    });
                });
        }

        if self.show_help {
            let mut open = self.show_help;
            egui::Window::new("Keyboard shortcuts")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, help_ui);
            self.show_help = open;
        }

        let font_size = self.config.font_size;
        let padding = self.config.padding;

        let mut pending_size: Option<(usize, usize)> = None;
        let mut pending_scroll = 0;
        let mut pending_input: Vec<u8> = Vec::new();

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::BG))
            .show(ui, |ui| {
                let Some(tab) = self.tabs.get_mut(self.active) else {
                    ui.centered_and_justified(|ui| {
                        ui.label("No open tabs - press + to start one");
                    });
                    return;
                };
                let snapshot = tab.emulator.snapshot();
                let output =
                    terminal_view::show(ui, &snapshot, font_size, padding, &mut tab.selection);
                pending_size = output.size;
                pending_scroll = output.scroll;

                let events = ctx.input(|i| i.events.clone());
                pending_input = keys::encode_events(&events, tab.emulator.mode());
            });

        if let Some(tab) = self.tabs.get_mut(self.active) {
            if let Some((cols, rows)) = pending_size {
                self.grid_size = (cols, rows);
                tab.emulator.resize(cols, rows);
                tab.pty.resize(cols as u16, rows as u16);
            }
            if pending_scroll != 0 {
                tab.emulator.scroll_display(pending_scroll);
            }
            if !pending_input.is_empty() && tab.pty.write(&pending_input).is_ok() {
                tab.emulator.scroll_to_bottom();
            }
        }

        if self.last_save.elapsed() >= AUTOSAVE_INTERVAL {
            self.save_session(ctx);
            self.last_save = Instant::now();
        }
        // Registered last so the resize grips win over the title bar drag area.
        self.edge_resize(ui);

        // Wake up regularly so autosave also happens while the terminal is idle.
        ctx.request_repaint_after(AUTOSAVE_INTERVAL);
    }
}

fn help_ui(ui: &mut egui::Ui) {
    let rows = [
        ("Ctrl+Shift+T", "New tab"),
        ("Ctrl+Shift+W", "Close tab"),
        ("Ctrl+Tab / Ctrl+PageDown", "Next tab"),
        ("Ctrl+Shift+Tab / Ctrl+PageUp", "Previous tab"),
        ("Shift+PageUp / Shift+PageDown", "Scroll scrollback"),
        ("Ctrl+Shift+C", "Copy selection"),
        ("Ctrl+V", "Paste"),
        ("Ctrl+Shift+B", "Toggle sidebar"),
        ("F1", "Toggle this help"),
    ];
    egui::Grid::new("shortcut-grid")
        .num_columns(2)
        .spacing([24.0, 4.0])
        .show(ui, |ui| {
            for (keys, action) in rows {
                ui.label(RichText::new(keys).monospace().color(theme::ACCENT));
                ui.label(action);
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ui.label(
        RichText::new(format!(
            "Config: {}",
            crate::config::Config::path().display()
        ))
        .small()
        .color(theme::MUTED),
    );
    ui.label(
        RichText::new(format!(
            "Session: {}",
            crate::session::SessionState::path().display()
        ))
        .small()
        .color(theme::MUTED),
    );
}

impl Drop for App {
    fn drop(&mut self) {
        if self.owns_control_socket {
            let _ = std::fs::remove_file(control::socket_path());
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Shortcut {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    ScrollUp,
    ScrollDown,
    ToggleHelp,
    CopySelection,
    ToggleSidebar,
}

fn display_path(path: PathBuf) -> String {
    let home = crate::platform::home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn load_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let png = include_bytes!("../packaging/icons/hicolor/64x64/apps/lterm.png");
    let data = eframe::icon_data::from_png_bytes(png).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [data.width as usize, data.height as usize],
        &data.rgba,
    );
    Some(ctx.load_texture("lterm-icon", image, egui::TextureOptions::LINEAR))
}
