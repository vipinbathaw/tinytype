//! Insert text into whichever app has focus: put it on the clipboard, send the
//! paste shortcut, then restore the previous text/image clipboard.

use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use arboard::{Clipboard, ImageData};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

use crate::platform;

#[derive(Debug)]
pub struct InsertReport {
    pub clipboard_restored: bool,
    pub note: Option<String>,
}

enum Snapshot {
    Text(String),
    Image {
        width: usize,
        height: usize,
        bytes: Vec<u8>,
    },
    Nothing,
}

impl Snapshot {
    fn restorable(&self) -> bool {
        !matches!(self, Snapshot::Nothing)
    }
}

fn take_snapshot(clipboard: &mut Clipboard) -> Snapshot {
    // Prefer text: most clipboard managers and apps put plain text first. If
    // there is no text, try to preserve an image (screenshots, copied pictures).
    if let Ok(text) = clipboard.get_text() {
        if !text.is_empty() {
            return Snapshot::Text(text);
        }
    }
    if let Ok(image) = clipboard.get_image() {
        return Snapshot::Image {
            width: image.width,
            height: image.height,
            bytes: image.bytes.into_owned(),
        };
    }
    Snapshot::Nothing
}

fn restore_snapshot(clipboard: &mut Clipboard, snapshot: Snapshot) {
    match snapshot {
        Snapshot::Text(text) => {
            let _ = clipboard.set_text(text);
        }
        Snapshot::Image {
            width,
            height,
            bytes,
        } => {
            let _ = clipboard.set_image(ImageData {
                width,
                height,
                bytes: bytes.into(),
            });
        }
        Snapshot::Nothing => {}
    }
}

/// The virtual key for "v" that works while Cmd/Ctrl is held.
fn paste_key() -> Key {
    #[cfg(target_os = "macos")]
    {
        Key::Other(0x09) // kVK_ANSI_V
    }
    #[cfg(windows)]
    {
        Key::Other(0x56) // VK_V
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Key::Other(0x76) // X11 keysym for 'v'
    }
}

fn send_paste_shortcut() -> Result<()> {
    let settings = Settings {
        open_prompt_to_get_permissions: false,
        ..Settings::default()
    };
    let mut enigo =
        Enigo::new(&settings).map_err(|e| anyhow!("could not create input simulator: {e}"))?;
    let modifier = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };

    enigo
        .key(modifier, Direction::Press)
        .map_err(|e| anyhow!("could not hold paste modifier: {e}"))?;
    let click = enigo.key(paste_key(), Direction::Click);
    let release = enigo.key(modifier, Direction::Release);
    click.map_err(|e| anyhow!("could not press paste key: {e}"))?;
    release.map_err(|e| anyhow!("could not release paste modifier: {e}"))?;
    Ok(())
}

/// Paste `text` into the focused app. On permission or input-simulation errors
/// the transcript is deliberately LEFT on the clipboard so the user can paste
/// it manually; the previous clipboard is not restored in that case.
pub fn insert_text(text: &str, restore: bool, delay_ms: u64) -> Result<InsertReport> {
    if text.is_empty() {
        bail!("nothing to insert");
    }

    if !platform::accessibility_trusted() {
        if let Ok(mut clipboard) = Clipboard::new() {
            let _ = clipboard.set_text(text);
        }
        bail!(
            "Accessibility permission is not granted; the transcript was copied to the clipboard.\n{}",
            platform::permission_help()
        );
    }

    let mut clipboard = Clipboard::new().context("could not access the system clipboard")?;
    let snapshot = if restore {
        take_snapshot(&mut clipboard)
    } else {
        Snapshot::Nothing
    };

    clipboard
        .set_text(text)
        .context("could not put the transcript on the clipboard")?;

    if let Err(e) = send_paste_shortcut() {
        bail!(
            "{e}\nThe transcript was left on the clipboard so you can paste it manually. {}",
            platform::permission_help()
        );
    }

    let mut note = None;
    let mut clipboard_restored = false;
    if restore && snapshot.restorable() {
        if delay_ms > 0 {
            thread::sleep(Duration::from_millis(delay_ms));
        }
        // Only restore if the clipboard still holds our transcript. If another
        // app or a clipboard manager replaced it in the meantime, keep its data.
        match clipboard.get_text() {
            Ok(current) if current == text => {
                restore_snapshot(&mut clipboard, snapshot);
                clipboard_restored = true;
            }
            _ => {
                note = Some(
                    "clipboard changed while pasting; previous clipboard was not restored".into(),
                );
            }
        }
    } else if restore {
        note = Some(
            "previous clipboard was empty or in an unsupported format (e.g. files); transcript left on clipboard"
                .into(),
        );
    }

    Ok(InsertReport {
        clipboard_restored,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real clipboard, so it only runs when explicitly requested:
    /// `cargo test -- --ignored clipboard`.
    #[test]
    #[ignore]
    fn clipboard_text_and_image_snapshots_roundtrip() {
        let mut cb = Clipboard::new().unwrap();
        let original_text = cb.get_text().ok();

        cb.set_text("tinytype-sentinel").unwrap();
        let snap = take_snapshot(&mut cb);
        assert!(matches!(snap, Snapshot::Text(ref t) if t == "tinytype-sentinel"));
        cb.set_text("transcript").unwrap();
        restore_snapshot(&mut cb, snap);
        assert_eq!(cb.get_text().unwrap(), "tinytype-sentinel");

        // A 2x2 RGBA image, as produced by get_image().
        let bytes = vec![
            255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        cb.set_image(ImageData {
            width: 2,
            height: 2,
            bytes: bytes.clone().into(),
        })
        .unwrap();
        let snap = take_snapshot(&mut cb);
        assert!(matches!(
            snap,
            Snapshot::Image {
                width: 2,
                height: 2,
                ..
            }
        ));
        cb.set_text("transcript").unwrap();
        restore_snapshot(&mut cb, snap);
        let image = cb.get_image().unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(image.bytes.as_ref(), &bytes[..]);

        match original_text {
            Some(text) => {
                let _ = cb.set_text(text);
            }
            None => {
                let _ = cb.clear();
            }
        }
    }
}
