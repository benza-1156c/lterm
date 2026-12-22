//! Translation of egui input events into bytes for the PTY.

use alacritty_terminal::term::TermMode;
use egui::{Event, Key, Modifiers};

/// Encode a batch of egui events, preserving order.
///
/// Handling the batch as a whole lets us pair "Alt+key" with the text event
/// that egui emits right after it, without sending the character twice.
pub fn encode_events(events: &[Event], mode: TermMode) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pending_alt_text = false;

    for event in events {
        match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if let Some(bytes) = encode_key(*key, *modifiers, mode) {
                    out.extend_from_slice(&bytes);
                    pending_alt_text = false;
                } else {
                    pending_alt_text = modifiers.alt && !modifiers.ctrl && is_text_key(*key);
                }
            }
            Event::Text(text) => {
                if pending_alt_text {
                    out.push(0x1b);
                }
                pending_alt_text = false;
                out.extend_from_slice(text.as_bytes());
            }
            Event::Paste(text) => {
                pending_alt_text = false;
                out.extend_from_slice(&encode_paste(text, mode));
            }
            // egui converts Ctrl+C / Ctrl+X into Copy / Cut; a terminal must
            // still receive the control characters.
            Event::Copy => out.push(0x03),
            Event::Cut => out.push(0x18),
            _ => pending_alt_text = false,
        }
    }

    out
}

fn encode_paste(text: &str, mode: TermMode) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let mut out = Vec::with_capacity(text.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(text.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        text.into_bytes()
    }
}

fn is_text_key(key: Key) -> bool {
    matches!(
        key,
        Key::A
            | Key::B
            | Key::C
            | Key::D
            | Key::E
            | Key::F
            | Key::G
            | Key::H
            | Key::I
            | Key::J
            | Key::K
            | Key::L
            | Key::M
            | Key::N
            | Key::O
            | Key::P
            | Key::Q
            | Key::R
            | Key::S
            | Key::T
            | Key::U
            | Key::V
            | Key::W
            | Key::X
            | Key::Y
            | Key::Z
            | Key::Num0
            | Key::Num1
            | Key::Num2
            | Key::Num3
            | Key::Num4
            | Key::Num5
            | Key::Num6
            | Key::Num7
            | Key::Num8
            | Key::Num9
            | Key::Space
            | Key::Minus
            | Key::Equals
            | Key::Comma
            | Key::Period
            | Key::Slash
            | Key::Semicolon
            | Key::Quote
            | Key::Backtick
            | Key::OpenBracket
            | Key::CloseBracket
            | Key::Backslash
    )
}

/// Encode a single key press (already excluding pure text keys).
pub fn encode_key(key: Key, modifiers: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    let Modifiers {
        ctrl, alt, shift, ..
    } = modifiers;
    let app_cursor = mode.contains(TermMode::APP_CURSOR);

    // Control characters (Ctrl+letter and friends).
    if ctrl && let Some(byte) = control_byte(key) {
        return Some(if alt { vec![0x1b, byte] } else { vec![byte] });
    }

    let param = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let has_mod = shift || alt || ctrl;

    let encoded = match key {
        Key::Enter => "\r".to_string(),
        Key::Tab if shift => "\x1b[Z".to_string(),
        Key::Tab => "\t".to_string(),
        Key::Backspace if ctrl => "\x08".to_string(),
        Key::Backspace => "\x7f".to_string(),
        Key::Escape => "\x1b".to_string(),
        Key::ArrowUp => cursor_key('A', app_cursor, param, has_mod),
        Key::ArrowDown => cursor_key('B', app_cursor, param, has_mod),
        Key::ArrowRight => cursor_key('C', app_cursor, param, has_mod),
        Key::ArrowLeft => cursor_key('D', app_cursor, param, has_mod),
        Key::Home => cursor_key('H', app_cursor, param, has_mod),
        Key::End => cursor_key('F', app_cursor, param, has_mod),
        Key::Insert => tilde_key(2, param, has_mod),
        Key::Delete => tilde_key(3, param, has_mod),
        Key::PageUp => tilde_key(5, param, has_mod),
        Key::PageDown => tilde_key(6, param, has_mod),
        Key::F1 => function_key('P', param, has_mod),
        Key::F2 => function_key('Q', param, has_mod),
        Key::F3 => function_key('R', param, has_mod),
        Key::F4 => function_key('S', param, has_mod),
        Key::F5 => tilde_key(15, param, has_mod),
        Key::F6 => tilde_key(17, param, has_mod),
        Key::F7 => tilde_key(18, param, has_mod),
        Key::F8 => tilde_key(19, param, has_mod),
        Key::F9 => tilde_key(20, param, has_mod),
        Key::F10 => tilde_key(21, param, has_mod),
        Key::F11 => tilde_key(23, param, has_mod),
        Key::F12 => tilde_key(24, param, has_mod),
        // Letters and other printable keys are handled by `Event::Text`.
        _ => return None,
    };

    Some(encoded.into_bytes())
}

fn control_byte(key: Key) -> Option<u8> {
    let byte = match key {
        Key::A => 0x01,
        Key::B => 0x02,
        Key::C => 0x03,
        Key::D => 0x04,
        Key::E => 0x05,
        Key::F => 0x06,
        Key::G => 0x07,
        Key::H => 0x08,
        Key::I => 0x09,
        Key::J => 0x0a,
        Key::K => 0x0b,
        Key::L => 0x0c,
        Key::M => 0x0d,
        Key::N => 0x0e,
        Key::O => 0x0f,
        Key::P => 0x10,
        Key::Q => 0x11,
        Key::R => 0x12,
        Key::S => 0x13,
        Key::T => 0x14,
        Key::U => 0x15,
        Key::V => 0x16,
        Key::W => 0x17,
        Key::X => 0x18,
        Key::Y => 0x19,
        Key::Z => 0x1a,
        Key::Space => 0x00,
        Key::OpenBracket => 0x1b,
        Key::Backslash => 0x1c,
        Key::CloseBracket => 0x1d,
        Key::Num2 => 0x00,
        Key::Num6 => 0x1e,
        Key::Minus => 0x1f,
        _ => return None,
    };
    Some(byte)
}

fn cursor_key(final_char: char, app_cursor: bool, param: u8, has_mod: bool) -> String {
    if has_mod {
        format!("\x1b[1;{param}{final_char}")
    } else if app_cursor {
        format!("\x1bO{final_char}")
    } else {
        format!("\x1b[{final_char}")
    }
}

fn tilde_key(number: u8, param: u8, has_mod: bool) -> String {
    if has_mod {
        format!("\x1b[{number};{param}~")
    } else {
        format!("\x1b[{number}~")
    }
}

fn function_key(final_char: char, param: u8, has_mod: bool) -> String {
    if has_mod {
        format!("\x1b[1;{param}{final_char}")
    } else {
        format!("\x1bO{final_char}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    fn key_event(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn ctrl() -> Modifiers {
        Modifiers {
            ctrl: true,
            ..Default::default()
        }
    }

    #[test]
    fn ctrl_c_sends_etx() {
        let bytes = encode_events(&[key_event(Key::C, ctrl())], TermMode::empty());
        assert_eq!(bytes, vec![0x03]);
    }

    #[test]
    fn arrows_follow_app_cursor_mode() {
        let event = key_event(Key::ArrowUp, Modifiers::default());
        assert_eq!(
            encode_events(std::slice::from_ref(&event), TermMode::empty()),
            b"\x1b[A".to_vec()
        );
        assert_eq!(
            encode_events(&[event], TermMode::APP_CURSOR),
            b"\x1bOA".to_vec()
        );
    }

    #[test]
    fn modified_arrow_uses_csi_param() {
        let modifiers = Modifiers {
            shift: true,
            ..Default::default()
        };
        let bytes = encode_events(&[key_event(Key::ArrowLeft, modifiers)], TermMode::empty());
        assert_eq!(bytes, b"\x1b[1;2D".to_vec());
    }

    #[test]
    fn alt_letter_is_prefixed_once() {
        let modifiers = Modifiers {
            alt: true,
            ..Default::default()
        };
        let events = [key_event(Key::B, modifiers), Event::Text("b".into())];
        assert_eq!(encode_events(&events, TermMode::empty()), b"\x1bb".to_vec());
    }

    #[test]
    fn paste_is_bracketed_when_mode_is_set() {
        let event = Event::Paste("hi\nthere".into());
        assert_eq!(
            encode_events(std::slice::from_ref(&event), TermMode::empty()),
            b"hi\rthere".to_vec()
        );
        assert_eq!(
            encode_events(&[event], TermMode::BRACKETED_PASTE),
            b"\x1b[200~hi\rthere\x1b[201~".to_vec()
        );
    }
}
