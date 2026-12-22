# lterm

A fast, minimal tabbed terminal written in Rust, built around a real terminal
emulator - with session restore and an MCP bridge so AI agents can drive the
same tabs you see.

![lterm screenshot](docs/screenshot.png)

## Features

- **Tabs with a proper sidebar** - searchable tab list, per-tab working
  directory, close on hover or middle-click, and new tabs that inherit the
  current directory
- **Full ANSI/VT emulation** on top of `alacritty_terminal`: 256-color and
  truecolor output, scrollback, bracketed paste, application cursor keys, wide
  characters
- **Session restore** - tabs, working directories, scrollback, active tab,
  window size and sidebar state survive a reboot
- **AI control (MCP)** - the bundled `lterm-mcp` server lets an AI agent open
  tabs, run commands and read the screen while you watch (and type along in the
  same shell)
- **Light and native** - egui + OpenGL (glow), an ~11 MB binary, no webview,
  ~130 MB RSS (mostly the GPU driver)
- **Cross-platform** - Linux (Wayland/X11), macOS and Windows (ConPTY), with
  per-OS paths, shell and process handling

## Install

### Arch Linux

```bash
cd packaging/arch
makepkg -si
```

Installs `lterm`, `lterm-mcp`, a desktop entry and the license through pacman.
(With a rustup toolchain, use `makepkg -si --nodeps`.)

### Cargo

```bash
cargo install --path .
```

### From source

```bash
cargo run --release
# or
cargo build --release && ./target/release/lterm
```

Requires a recent Rust toolchain (edition 2024). On Wayland the window is
borderless and lterm draws its own title bar, so resizing is done through the
compositor (e.g. `Alt`+right-drag on KWin) or the maximize button.

## Usage

| Shortcut | Action |
|---|---|
| `Ctrl+Shift+T` | New tab (in the current directory) |
| `Ctrl+Shift+W` | Close tab |
| `Ctrl+Tab` / `Ctrl+PageDown` | Next tab |
| `Ctrl+Shift+Tab` / `Ctrl+PageUp` | Previous tab |
| `Ctrl+Shift+B` | Toggle sidebar |
| `Shift+PageUp` / `Shift+PageDown` | Scroll scrollback |
| Mouse wheel | Scroll scrollback |
| Drag with the mouse | Select text |
| `Ctrl+Shift+C` | Copy selection |
| `Ctrl+V` | Paste |
| `F1` | Shortcut help |

Everything else is forwarded to the shell, so `Ctrl+C` still sends SIGINT.

## Configuration

`~/.config/lterm/config.toml` (all fields optional):

```toml
# Shell to spawn. Defaults to $SHELL.
shell = "/bin/bash"

# Monospace font size in points.
font_size = 14.0

# Scrollback history kept by the emulator.
scrollback = 10000

# Padding around the terminal grid, in points.
padding = 6.0

# Optional custom monospace font (path to .ttf/.otf).
# font_path = "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf"

# How many scrollback lines per tab are persisted in the session.
scrollback_restore_lines = 200
```

The sidebar's `settings.toml` entry opens this file in `$EDITOR` inside a new
tab.

## AI control (MCP)

lterm ships an MCP bridge, `lterm-mcp`, so an AI client can drive the same tabs
you see on screen. The GUI listens on a local Unix socket
(`$XDG_RUNTIME_DIR/lterm/control.sock`, mode 0600, same user only); the bridge
speaks MCP over stdio and forwards tool calls to it.

Tools: `list_tabs`, `new_tab`, `close_tab`, `focus_tab`, `send_text`,
`run_command`, `read_screen`, `read_scrollback`.

Configure your client (keep lterm running):

opencode (`opencode.json`):

```json
{ "mcp": { "lterm": { "type": "local", "command": ["lterm-mcp"] } } }
```

Claude Desktop / other MCP clients:

```json
{ "mcpServers": { "lterm": { "command": "lterm-mcp" } } }
```

Everything the AI does happens in the visible terminal: you can watch it and
type into the same shell yourself. (Unix only for now.)

## Session persistence

- Stored at `~/.local/state/lterm/session.json` (respects `XDG_STATE_HOME`;
  macOS: `~/Library/Application Support`; Windows: `%LOCALAPPDATA%`).
- Shell processes cannot survive a reboot, so a restored tab is a **fresh
  shell** started in the saved `cwd`, with the saved scrollback replayed above
  the prompt. Soft-wrapped lines are rejoined before saving so they re-wrap
  cleanly at a different window width; restored lines are plain text (live
  lines keep their colors).
- Saved every 5 seconds (also while idle) and on window close.

## Architecture

```
src/
├── main.rs            # GUI entry point: config + session -> eframe
├── lib.rs             # library root shared by both binaries
├── bin/lterm-mcp.rs   # MCP bridge binary (stdio -> control socket)
├── app.rs             # App state: tabs, shortcuts, autosave, orchestration
├── config.rs          # ~/.config/lterm/config.toml
├── platform.rs        # per-OS paths, default shell, process cwd
├── session.rs         # ~/.local/state/lterm/session.json (serde)
├── control/           # AI control channel (UI-agnostic)
│   ├── mod.rs         # request/response protocol + socket path
│   ├── server.rs      # Unix socket server inside the GUI
│   ├── mcp.rs         # MCP stdio server (JSON-RPC 2.0)
│   └── tools.rs       # tool catalogue (single source of truth)
├── term/              # terminal core - no UI dependencies
│   ├── pty.rs         # shell process + PTY reader thread
│   ├── emulator.rs    # alacritty_terminal wrapper, render Snapshot
│   └── keys.rs        # egui events -> ANSI input bytes
└── ui/                # egui rendering
    ├── theme.rs       # colors, fonts (incl. Thai fallback), cell metrics
    ├── sidebar.rs     # tab list, search, settings shortcuts
    ├── title_bar.rs   # window controls + drag area (borderless Wayland)
    └── terminal_view.rs # grid painting, cursor, selection, scroll
```

The `term` layer is UI-agnostic: it exposes plain data (`Snapshot`, `Rgb`,
`TermEvent`) so the rendering backend could be swapped without touching the
terminal logic. Control requests from the MCP bridge are executed on the UI
thread, so AI actions and your own typing share the same state safely.

## Development

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI (`.github/workflows/ci.yml`) runs those on Ubuntu, macOS and Windows on
every push/PR, and builds the Arch package in an `archlinux` container.

## Releasing

Versions are cut with the helper script:

```bash
./scripts/release.sh 0.2.0   # bumps Cargo.toml + PKGBUILD, commits, tags v0.2.0
git push && git push --tags
```

Pushing the tag runs `.github/workflows/release.yml`, which builds the Linux,
macOS and Windows binaries plus the Arch package and attaches them to a
GitHub Release with generated notes.

The same workflow updates the AUR package when these repository secrets are
set: `AUR_USERNAME`, `AUR_EMAIL` and `AUR_SSH_PRIVATE_KEY` (an SSH key
registered on aur.archlinux.org). First-time AUR setup:

```bash
git clone ssh://aur@aur.archlinux.org/lterm.git
cp packaging/aur/PKGBUILD lterm/
cd lterm && makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO && git commit -m "Initial upload" && git push
```

## License

MIT - see [LICENSE](LICENSE).
