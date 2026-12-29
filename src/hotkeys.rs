//! Friendly shortcut strings ("alt+space", "ctrl+alt+space") -> global-hotkey.

use anyhow::{Result, bail};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

#[derive(Clone, Debug)]
pub struct Shortcut {
    /// Original text from the config, used in logs and `status`.
    pub spec: String,
    /// The registered global hotkey.
    pub hotkey: HotKey,
}

/// Empty, "none", "off" and "disabled" all mean "do not register this shortcut".
pub fn is_disabled(spec: &str) -> bool {
    matches!(
        spec.trim().to_ascii_lowercase().as_str(),
        "" | "none" | "off" | "disabled"
    )
}

pub fn parse_shortcut(spec: &str) -> Result<Shortcut> {
    let raw = spec.trim();
    if raw.is_empty() {
        bail!("shortcut is empty");
    }
    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;

    for token in raw.split('+') {
        let t = token.trim().to_ascii_lowercase();
        if t.is_empty() {
            bail!("invalid shortcut `{raw}`: empty token");
        }
        let modifier = match t.as_str() {
            "ctrl" | "control" | "ctl" => Some(Modifiers::CONTROL),
            "alt" | "opt" | "option" => Some(Modifiers::ALT),
            "shift" => Some(Modifiers::SHIFT),
            "cmd" | "command" | "super" | "meta" | "win" | "windows" => Some(Modifiers::META),
            "mod" | "cmdorctrl" => Some(if cfg!(target_os = "macos") {
                Modifiers::META
            } else {
                Modifiers::CONTROL
            }),
            _ => None,
        };
        if let Some(m) = modifier {
            mods |= m;
            continue;
        }
        if key.is_some() {
            bail!("invalid shortcut `{raw}`: more than one non-modifier key");
        }
        key = Some(parse_key(&t, raw)?);
    }

    let Some(key) = key else {
        bail!("invalid shortcut `{raw}`: it needs a key (for example alt+space)");
    };
    Ok(Shortcut {
        spec: raw.to_string(),
        hotkey: HotKey::new(Some(mods), key),
    })
}

fn parse_key(t: &str, raw: &str) -> Result<Code> {
    if t.len() == 1 {
        let c = t.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            return Ok(match c {
                'a' => Code::KeyA,
                'b' => Code::KeyB,
                'c' => Code::KeyC,
                'd' => Code::KeyD,
                'e' => Code::KeyE,
                'f' => Code::KeyF,
                'g' => Code::KeyG,
                'h' => Code::KeyH,
                'i' => Code::KeyI,
                'j' => Code::KeyJ,
                'k' => Code::KeyK,
                'l' => Code::KeyL,
                'm' => Code::KeyM,
                'n' => Code::KeyN,
                'o' => Code::KeyO,
                'p' => Code::KeyP,
                'q' => Code::KeyQ,
                'r' => Code::KeyR,
                's' => Code::KeyS,
                't' => Code::KeyT,
                'u' => Code::KeyU,
                'v' => Code::KeyV,
                'w' => Code::KeyW,
                'x' => Code::KeyX,
                'y' => Code::KeyY,
                'z' => Code::KeyZ,
                _ => unreachable!(),
            });
        }
        if c.is_ascii_digit() {
            return Ok(match c {
                '0' => Code::Digit0,
                '1' => Code::Digit1,
                '2' => Code::Digit2,
                '3' => Code::Digit3,
                '4' => Code::Digit4,
                '5' => Code::Digit5,
                '6' => Code::Digit6,
                '7' => Code::Digit7,
                '8' => Code::Digit8,
                '9' => Code::Digit9,
                _ => unreachable!(),
            });
        }
    }

    if let Some(n) = t.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        let code = match n {
            1 => Some(Code::F1),
            2 => Some(Code::F2),
            3 => Some(Code::F3),
            4 => Some(Code::F4),
            5 => Some(Code::F5),
            6 => Some(Code::F6),
            7 => Some(Code::F7),
            8 => Some(Code::F8),
            9 => Some(Code::F9),
            10 => Some(Code::F10),
            11 => Some(Code::F11),
            12 => Some(Code::F12),
            13 => Some(Code::F13),
            14 => Some(Code::F14),
            15 => Some(Code::F15),
            16 => Some(Code::F16),
            17 => Some(Code::F17),
            18 => Some(Code::F18),
            19 => Some(Code::F19),
            20 => Some(Code::F20),
            21 => Some(Code::F21),
            22 => Some(Code::F22),
            23 => Some(Code::F23),
            24 => Some(Code::F24),
            _ => None,
        };
        if let Some(code) = code {
            return Ok(code);
        }
    }

    let code = match t {
        "space" | "spacebar" => Code::Space,
        "enter" | "return" => Code::Enter,
        "tab" => Code::Tab,
        "esc" | "escape" => Code::Escape,
        "backspace" => Code::Backspace,
        "delete" | "del" => Code::Delete,
        "insert" | "ins" => Code::Insert,
        "home" => Code::Home,
        "end" => Code::End,
        "pageup" | "pgup" => Code::PageUp,
        "pagedown" | "pgdn" => Code::PageDown,
        "up" | "arrowup" => Code::ArrowUp,
        "down" | "arrowdown" => Code::ArrowDown,
        "left" | "arrowleft" => Code::ArrowLeft,
        "right" | "arrowright" => Code::ArrowRight,
        "minus" | "-" => Code::Minus,
        "equal" | "=" => Code::Equal,
        "comma" | "," => Code::Comma,
        "period" | "." => Code::Period,
        "slash" | "/" => Code::Slash,
        "backslash" | "\\" => Code::Backslash,
        "semicolon" | ";" => Code::Semicolon,
        "quote" | "'" => Code::Quote,
        "backquote" | "`" => Code::Backquote,
        "bracketleft" | "[" => Code::BracketLeft,
        "bracketright" | "]" => Code::BracketRight,
        "printscreen" => Code::PrintScreen,
        "pause" => Code::Pause,
        "capslock" => Code::CapsLock,
        _ => bail!("invalid shortcut `{raw}`: unknown key `{t}`"),
    };
    Ok(code)
}

/// Friendly platform-aware display: "⌥⇧Space" on macOS, "Ctrl+Alt+Space" elsewhere.
pub fn pretty(spec: &str) -> String {
    let Ok(parsed) = parse_shortcut(spec) else {
        return spec.to_string();
    };
    let hk = parsed.hotkey;
    if cfg!(target_os = "macos") {
        let mut out = String::new();
        if hk.mods.contains(Modifiers::CONTROL) {
            out.push('⌃');
        }
        if hk.mods.contains(Modifiers::ALT) {
            out.push('⌥');
        }
        if hk.mods.contains(Modifiers::SHIFT) {
            out.push('⇧');
        }
        if hk.mods.contains(Modifiers::META) {
            out.push('⌘');
        }
        out.push_str(&pretty_key(hk.key, true));
        out
    } else {
        let mut parts = Vec::new();
        if hk.mods.contains(Modifiers::CONTROL) {
            parts.push("Ctrl".to_string());
        }
        if hk.mods.contains(Modifiers::ALT) {
            parts.push("Alt".to_string());
        }
        if hk.mods.contains(Modifiers::SHIFT) {
            parts.push("Shift".to_string());
        }
        if hk.mods.contains(Modifiers::META) {
            parts.push(if cfg!(windows) {
                "Win".into()
            } else {
                "Super".into()
            });
        }
        parts.push(pretty_key(hk.key, false));
        parts.join("+")
    }
}

fn pretty_key(code: Code, mac: bool) -> String {
    let name = format!("{code:?}");
    if mac {
        match name.as_str() {
            "Space" => "Space".into(),
            "Enter" => "↩".into(),
            "Tab" => "⇥".into(),
            "Escape" => "⎋".into(),
            "Backspace" => "⌫".into(),
            "Delete" => "⌦".into(),
            "ArrowUp" => "↑".into(),
            "ArrowDown" => "↓".into(),
            "ArrowLeft" => "←".into(),
            "ArrowRight" => "→".into(),
            _ if name.starts_with("Key") && name.len() == 4 => name[3..].to_string(),
            _ if name.starts_with("Digit") && name.len() == 6 => name[5..].to_string(),
            _ => name,
        }
    } else {
        match name.as_str() {
            "Space" => "Space".into(),
            "Enter" => "Enter".into(),
            _ if name.starts_with("Key") && name.len() == 4 => name[3..].to_string(),
            _ if name.starts_with("Digit") && name.len() == 6 => name[5..].to_string(),
            _ => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_friendly_shortcuts() {
        let s = parse_shortcut("alt+space").unwrap();
        assert_eq!(s.hotkey.mods, Modifiers::ALT);
        assert_eq!(s.hotkey.key, Code::Space);

        let s = parse_shortcut("Ctrl+Alt+Space").unwrap();
        assert_eq!(s.hotkey.mods, Modifiers::CONTROL | Modifiers::ALT);
        assert_eq!(s.hotkey.key, Code::Space);

        let s = parse_shortcut("mod+shift+l").unwrap();
        assert_eq!(s.hotkey.key, Code::KeyL);
        assert!(s.hotkey.mods.contains(Modifiers::SHIFT));
        assert!(s.hotkey.mods.contains(Modifiers::META) != cfg!(not(target_os = "macos")));
    }

    #[test]
    fn rejects_bad_shortcuts() {
        assert!(parse_shortcut("").is_err());
        assert!(parse_shortcut("alt+").is_err());
        assert!(parse_shortcut("alt+space+x").is_err());
        assert!(parse_shortcut("alt+nope").is_err());
        assert!(parse_shortcut("alt").is_err());
        assert!(is_disabled("none"));
        assert!(is_disabled(" off "));
    }
}
