# lterm

A lightweight, tabbed terminal emulator written in Rust, with session restore:
tabs, working directories and scrollback survive a reboot.

Built on:

| Layer | Crate | Role |
|---|---|---|
| Terminal core | [`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) | VT parsing, grid, scrollback |
| PTY | [`portable-pty`](https://crates.io/crates/portable_pty) | spawn the shell, read/write bytes |
| UI | [`eframe`/`egui`](https://crates.io/crates/eframe) | window, tab bar, terminal rendering |
| Persistence | `serde` + `serde_json` | `~/.local/state/lterm/session.json` |

## Install

### Arch Linux (PKGBUILD)

```bash
cd packaging/arch
makepkg -si
```

Installs `lterm`, a desktop entry and the license through pacman.

### Any platform (cargo)

```bash
cargo install --path .
```

### Build & run from source

```bash
cargo run --release
# or
cargo build --release && ./target/release/lterm
```

Requires a recent Rust toolchain (edition 2024). Works on Linux (Wayland and
X11), macOS and Windows (ConPTY).

On Wayland the window is borderless (the app draws its own title bar), so
resizing is done through the compositor (e.g. `Alt`+right-drag on KWin) or the
maximize button.

## Features

- Multiple tabs: scrollable tab strip, `+` to open, `×` on hover (or
  middle-click) to close
- Custom title bar on Wayland: tabs and window controls in one strip, the
  strip is draggable, double-click toggles maximize
- Full ANSI/VT emulation with scrollback (10 000 lines by default)
- 256-color + truecolor output, bracketed paste, application cursor keys
- Session restore: on restart each tab is re-opened in its last working
  directory with its last scrollback replayed above the prompt
- Thai text rendering via an automatic fallback font (Noto Sans Thai, TLWG...)
- Autosave every 5 seconds and on window close
- GPU-accelerated rendering through OpenGL (glow)
- MCP server (`lterm-mcp`) so AI agents can drive tabs, run commands and read
  the screen while you watch (and type in the same shell yourself)
- Text selection with the mouse and `Ctrl+Shift+C` to copy

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+Shift+T` | New tab (in the current directory) |
| `Ctrl+Shift+W` | Close tab |
| `Ctrl+Tab` / `Ctrl+PageDown` | Next tab |
| `Ctrl+Shift+Tab` / `Ctrl+PageUp` | Previous tab |
| `Shift+PageUp` / `Shift+PageDown` | Scroll scrollback |
| Mouse wheel | Scroll scrollback |
| `Ctrl+Shift+C` | Copy selection |
| `Ctrl+V` | Paste |
| `F1` | Shortcut help |

All other keys are forwarded to the shell.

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

## AI control (MCP)

lterm ships an MCP bridge, `lterm-mcp`, so an AI client can drive the same
tabs you see on screen. The GUI listens on a local Unix socket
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
  the prompt (colors of restored lines are lost; live lines keep their colors).
- Window size and the active tab are restored too.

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
    ├── tab_bar.rs     # tab bar widget
    └── terminal_view.rs # grid painting, cursor, scroll
```

The `term` layer is UI-agnostic: it exposes plain data (`Snapshot`, `Rgb`,
`TermEvent`) so the rendering backend could be swapped (e.g. to raw
`winit` + `wgpu`) without touching the terminal logic.

## Releasing

Versions are cut with the helper script:

```bash
./scripts/release.sh 0.2.0   # bumps Cargo.toml + PKGBUILD, commits, tags v0.2.0
git push && git push --tags
```

Pushing the tag runs `.github/workflows/release.yml`, which builds the Linux,
macOS and Windows binaries plus the Arch package and attaches them to a
GitHub Release with generated notes.

## CI

`.github/workflows/ci.yml` runs on every push/PR:

- format (`cargo fmt --check`, Linux only), clippy (`-D warnings`), tests and a
  release build on **Ubuntu, macOS and Windows**
- builds the Arch package with `makepkg` inside an `archlinux` container

## Tests

```bash
cargo test
```

Covers key encoding (Ctrl+C, arrows, alt-prefix, bracketed paste) and the
emulator (scrollback dump/replay).
