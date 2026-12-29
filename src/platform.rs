//! Small OS glue: native event pumping for global hotkeys, accessibility checks,
//! and optional feedback sounds.

#[derive(Clone, Copy, Debug)]
pub enum Sound {
    Start,
    Stop,
    Error,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Sound;
    use std::ffi::c_void;
    use std::process::{Command, Stdio};

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        /// Returns a Boolean (unsigned char): whether this process may post events
        /// that control other apps (Accessibility permission).
        fn AXIsProcessTrusted() -> u8;
        /// Same as above, with an options dictionary; `kAXTrustedCheckOptionPrompt`
        /// makes macOS show its "would like to control this computer" alert.
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
        #[allow(non_upper_case_globals)]
        static kAXTrustedCheckOptionPrompt: *const c_void;
    }

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        /// Wait up to `in_timeout` seconds for a queued Carbon event.
        fn ReceiveNextEvent(
            in_num_types: u32,
            in_list: *const c_void,
            in_timeout: f64,
            in_pull_event: u8,
            out_event: *mut *mut c_void,
        ) -> i32;
        fn SendEventToEventTarget(in_event: *mut c_void, in_target: *mut c_void) -> i32;
        fn ReleaseEvent(in_event: *mut c_void) -> i32;
        fn GetEventDispatcherTarget() -> *mut c_void;
    }

    pub fn accessibility_trusted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Ask macOS to show its Accessibility permission alert and register this
    /// process's responsible app in the Accessibility list. Only meaningful
    /// when the caller is attributed to tinytype.app (e.g. launched by launchd
    /// from the app bundle); from a terminal it would register the terminal.
    pub fn prompt_accessibility() -> bool {
        use objc2_foundation::{NSDictionary, NSNumber, NSString};
        unsafe {
            // kAXTrustedCheckOptionPrompt is a CFString constant; NSString is
            // toll-free bridged with CFString, and NSDictionary with CFDictionary.
            let key: &NSString = &*(kAXTrustedCheckOptionPrompt as *const NSString);
            let value = NSNumber::numberWithBool(true);
            let options = NSDictionary::from_slices(&[key], &[&*value]);
            AXIsProcessTrustedWithOptions(
                &*options as *const NSDictionary<NSString, NSNumber> as *const c_void,
            ) != 0
        }
    }

    /// True when this executable is running from inside a `.app` bundle.
    pub fn running_from_app_bundle() -> bool {
        std::env::current_exe()
            .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
            .unwrap_or(false)
    }

    /// Pull and dispatch queued Carbon events on the main thread.
    ///
    /// Carbon global hotkeys (`RegisterEventHotKey`, used by `global-hotkey`)
    /// arrive in the application's Carbon event queue. A bare CFRunLoop pump
    /// does NOT drain that queue in a CLI process (no NSApplication), so the
    /// hotkey handler would never fire; `ReceiveNextEvent` +
    /// `SendEventToEventTarget` is the actual Carbon event loop. Each call
    /// blocks for at most ~20 ms, which is also how the worker's quit flag is
    /// polled.
    pub fn pump_once() {
        unsafe {
            let mut event: *mut c_void = std::ptr::null_mut();
            // status == noErr (0) means an event was pulled; a timeout leaves it null.
            if ReceiveNextEvent(0, std::ptr::null(), 0.02, 1, &mut event) == 0 && !event.is_null() {
                SendEventToEventTarget(event, GetEventDispatcherTarget());
                ReleaseEvent(event);
            }
        }
    }

    pub fn open_accessibility_settings() {
        let _ = Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    pub fn open_microphone_settings() {
        let _ = Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    pub fn play_sound(kind: Sound) {
        let name = match kind {
            Sound::Start => "Tink",
            Sound::Stop => "Pop",
            Sound::Error => "Basso",
        };
        let _ = Command::new("/usr/bin/afplay")
            .arg(format!("/System/Library/Sounds/{name}.aiff"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    pub fn permission_help() -> String {
        "macOS needs Accessibility permission so tinytype can press Cmd+V in other apps.\n\
         Running from a terminal? Enable that terminal app (Ghostty, Terminal, …) in System Settings → Privacy & Security → Accessibility.\n\
         Using `tinytype service install`? Enable tinytype in that list (the service shows a permission prompt when it starts).\n\
         Command to open the pane: tinytype doctor --open"
            .to_string()
    }
}

#[cfg(windows)]
mod imp {
    use super::Sound;
    use std::time::Duration;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };

    pub fn accessibility_trusted() -> bool {
        true
    }

    pub fn prompt_accessibility() -> bool {
        false
    }

    pub fn running_from_app_bundle() -> bool {
        false
    }

    /// Pump the Win32 message queue on this thread so RegisterHotKey and the
    /// hidden global-hotkey window receive WM_HOTKEY.
    pub fn pump_once() {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    pub fn open_accessibility_settings() {}

    pub fn open_microphone_settings() {}

    pub fn play_sound(kind: Sound) {
        let ty: u32 = match kind {
            Sound::Start => 0x0000_0040, // MB_ICONASTERISK
            Sound::Stop => 0x0000_0000,  // MB_OK
            Sound::Error => 0x0000_0010, // MB_ICONHAND
        };
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(ty);
        }
    }

    pub fn permission_help() -> String {
        "Windows: no extra permission is normally needed. If paste does not work, try running tinytype \
         as the same user/elevation level as the target app."
            .to_string()
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::Sound;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    pub fn accessibility_trusted() -> bool {
        true
    }

    pub fn prompt_accessibility() -> bool {
        false
    }

    pub fn running_from_app_bundle() -> bool {
        false
    }

    pub fn pump_once() {
        // global-hotkey's X11 backend runs its own thread and event loop.
        std::thread::sleep(Duration::from_millis(15));
    }

    pub fn open_accessibility_settings() {}

    pub fn open_microphone_settings() {}

    pub fn play_sound(kind: Sound) {
        // Best effort: freedesktop sound theme via canberra. Silently skipped when unavailable.
        let id = match kind {
            Sound::Start => "audio-volume-change",
            Sound::Stop => "bell",
            Sound::Error => "dialog-error",
        };
        let _ = Command::new("canberra-gtk-play")
            .arg("-i")
            .arg(id)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    pub fn permission_help() -> String {
        "Linux notes:\n\
         - Global hotkeys and paste target X11 (or XWayland). Native Wayland compositors do not expose global hotkeys.\n\
         - Use `tinytype toggle` / `tinytype language next` from a desktop-environment custom shortcut as a Wayland workaround.\n\
         - Install the ALSA runtime library (libasound2) and an X11 session for the default build."
            .to_string()
    }
}

pub use imp::{
    accessibility_trusted, open_accessibility_settings, open_microphone_settings, permission_help,
    play_sound, prompt_accessibility, pump_once, running_from_app_bundle,
};
