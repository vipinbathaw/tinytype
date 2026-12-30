//! On-screen feedback: a small floating waveform while recording and brief
//! notices for language switches and errors.
//!
//! `Indicator` is the platform-neutral state shared between the worker thread
//! (which records and transcribes) and the main thread (which owns the native
//! event loop and draws the HUD). The audio callback feeds a normalized RMS
//! level into an atomic, so drawing never blocks the worker or the audio thread.
//! The macOS HUD is a borderless, non-activating `NSPanel` that never takes
//! focus or intercepts clicks; other platforms currently run without a HUD.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const NOTICE_MS: u64 = 1400;
const ERROR_MS: u64 = 2400;

/// What the indicator should currently show.
#[derive(Clone, Debug, PartialEq)]
pub enum UiState {
    Hidden,
    Recording { label: String },
    Notice { text: String, error: bool },
}

struct Inner {
    state: UiState,
    until: Option<Instant>,
}

/// Shared indicator state. Cheap to clone behind an `Arc`.
pub struct Indicator {
    inner: Mutex<Inner>,
    /// Last audio level, normalized to 0..1 and stored as `f32` bits.
    level: AtomicU32,
}

impl Indicator {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            inner: Mutex::new(Inner {
                state: UiState::Hidden,
                until: None,
            }),
            level: AtomicU32::new(0),
        })
    }

    /// Compact badge for the HUD, e.g. `en` -> `EN`, `zh-Hans` -> `ZH`.
    pub fn short_label(code: &str) -> String {
        code.split(['-', '_'])
            .next()
            .unwrap_or(code)
            .to_ascii_uppercase()
    }

    pub fn recording(&self, code: &str) {
        self.level.store(0, Ordering::Relaxed);
        if let Ok(mut inner) = self.inner.lock() {
            inner.state = UiState::Recording {
                label: Self::short_label(code),
            };
            inner.until = None;
        }
    }

    pub fn notice(&self, text: impl Into<String>) {
        self.set_notice(text.into(), false);
    }

    pub fn error(&self, text: impl Into<String>) {
        self.set_notice(text.into(), true);
    }

    fn set_notice(&self, text: String, error: bool) {
        let ttl = if error { ERROR_MS } else { NOTICE_MS };
        if let Ok(mut inner) = self.inner.lock() {
            inner.state = UiState::Notice { text, error };
            inner.until = Some(Instant::now() + Duration::from_millis(ttl));
        }
    }

    pub fn hide(&self) {
        self.level.store(0, Ordering::Relaxed);
        if let Ok(mut inner) = self.inner.lock() {
            inner.state = UiState::Hidden;
            inner.until = None;
        }
    }

    /// Current state, expiring timed notices lazily.
    #[cfg(target_os = "macos")]
    pub fn state(&self) -> UiState {
        let Ok(mut inner) = self.inner.lock() else {
            return UiState::Hidden;
        };
        if let Some(until) = inner.until {
            if Instant::now() >= until {
                inner.state = UiState::Hidden;
                inner.until = None;
            }
        }
        inner.state.clone()
    }

    /// Called from the audio callback with the chunk RMS. Maps roughly
    /// -45 dBFS..-10 dBFS to 0..1 with a fast attack / slow release.
    pub fn update_level(&self, rms: f32) {
        let db = 20.0 * rms.max(1e-5).log10();
        let target = ((db + 45.0) / 35.0).clamp(0.0, 1.0);
        let old = f32::from_bits(self.level.load(Ordering::Relaxed));
        let next = if target > old {
            old + (target - old) * 0.6
        } else {
            old + (target - old) * 0.25
        };
        self.level.store(next.to_bits(), Ordering::Relaxed);
    }

    #[cfg(target_os = "macos")]
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

#[cfg(target_os = "macos")]
pub use hud::Hud;

#[cfg(not(target_os = "macos"))]
pub struct Hud;

#[cfg(not(target_os = "macos"))]
impl Hud {
    pub fn create(_indicator: std::sync::Arc<Indicator>) -> Option<Self> {
        None
    }

    pub fn tick(&mut self) {}

    pub fn shutdown(&mut self) {}
}

#[cfg(target_os = "macos")]
mod hud {
    use std::cell::RefCell;
    use std::sync::Arc;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObjectProtocol};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSBezierPath, NSColor,
        NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightSemibold,
        NSForegroundColorAttributeName, NSPanel, NSScreen, NSStatusWindowLevel, NSStringDrawing,
        NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_foundation::{
        NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString,
    };

    use super::{Indicator, UiState};

    pub const BAR_COUNT: usize = 7;
    const HEIGHT: f64 = 42.0;
    const RECORDING_WIDTH: f64 = 144.0;
    const BOTTOM_MARGIN: f64 = 84.0;
    const LABEL_SIZE: f64 = 11.0;
    const NOTICE_SIZE: f64 = 13.0;
    const MAX_NOTICE_WIDTH: f64 = 520.0;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    enum ContentKind {
        #[default]
        Recording,
        Notice,
        Error,
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct DrawData {
        kind: ContentKind,
        bars: [f32; BAR_COUNT],
        text: String,
    }

    #[derive(Default)]
    struct HudIvars {
        data: RefCell<DrawData>,
    }

    define_class!(
        // SAFETY: NSView has no additional subclassing requirements beyond being
        // used on the main thread, which `MainThreadOnly` enforces.
        #[unsafe(super = NSView)]
        #[thread_kind = MainThreadOnly]
        #[ivars = HudIvars]
        struct HudView;

        // SAFETY: NSView already conforms to NSObjectProtocol.
        unsafe impl NSObjectProtocol for HudView {}

        impl HudView {
            #[unsafe(method(isFlipped))]
            fn is_flipped(&self) -> bool {
                true
            }

            // SAFETY: signature matches -[NSView drawRect:].
            #[unsafe(method(drawRect:))]
            fn draw_rect(&self, _dirty_rect: NSRect) {
                let data = self.ivars().data.borrow().clone();
                draw_hud(&data, self.bounds());
            }
        }
    );

    impl HudView {
        fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
            let view = Self::alloc(mtm).set_ivars(HudIvars::default());
            // SAFETY: `initWithFrame:` is NSView's designated initializer.
            unsafe { msg_send![super(view), initWithFrame: frame] }
        }

        fn set_data(&self, data: DrawData) {
            *self.ivars().data.borrow_mut() = data;
            self.setNeedsDisplay(true);
        }
    }

    fn srgba(r: f64, g: f64, b: f64, a: f64) -> Retained<NSColor> {
        NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a)
    }

    fn text_attributes(
        size: f64,
        weight: f64,
        color: Retained<NSColor>,
    ) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
        let font = NSFont::systemFontOfSize_weight(size, weight);
        let font_obj: Retained<AnyObject> = font.into_super().into_super();
        let color_obj: Retained<AnyObject> = color.into_super().into_super();
        // SAFETY: both are the documented attribute keys and the values have
        // the types AppKit expects (NSFont and NSColor).
        let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        NSDictionary::from_retained_objects(&keys, &[font_obj, color_obj])
    }

    fn measure_text(text: &str, size: f64, weight: f64) -> NSSize {
        let string = NSString::from_str(text);
        let attrs = text_attributes(size, weight, srgba(1.0, 1.0, 1.0, 1.0));
        // SAFETY: `attrs` contains valid AppKit text attributes.
        unsafe { string.sizeWithAttributes(Some(&attrs)) }
    }

    fn draw_hud(data: &DrawData, bounds: NSRect) {
        let width = bounds.size.width;
        let height = bounds.size.height;
        if width <= 0.0 || height <= 0.0 {
            return;
        }

        // Pill background with a hairline border.
        let pill_rect = NSRect::new(
            NSPoint::new(0.5, 0.5),
            NSSize::new(width - 1.0, height - 1.0),
        );
        let radius = (height - 1.0) / 2.0;
        let pill =
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(pill_rect, radius, radius);
        srgba(0.08, 0.08, 0.10, 0.90).setFill();
        pill.fill();
        srgba(1.0, 1.0, 1.0, 0.12).setStroke();
        pill.setLineWidth(1.0);
        pill.stroke();

        match data.kind {
            ContentKind::Recording => {
                // Animated rounded bars, vertically centered.
                let bar_w = 5.0f64;
                let gap = 6.0f64;
                let start_x = 17.0f64;
                srgba(0.96, 0.96, 0.98, 0.96).setFill();
                for (i, &bar_h) in data.bars.iter().enumerate() {
                    let h = (bar_h as f64).clamp(4.0, height - 16.0);
                    let x = start_x + i as f64 * (bar_w + gap);
                    let y = (height - h) / 2.0;
                    let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(bar_w, h));
                    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                        rect,
                        bar_w / 2.0,
                        bar_w / 2.0,
                    );
                    path.fill();
                }

                // Language badge on the right.
                if !data.text.is_empty() {
                    let color = srgba(1.0, 1.0, 1.0, 0.55);
                    let string = NSString::from_str(&data.text);
                    let attrs = text_attributes(LABEL_SIZE, unsafe { NSFontWeightSemibold }, color);
                    // SAFETY: valid attributes; flipped view => point is the top-left.
                    let size = unsafe { string.sizeWithAttributes(Some(&attrs)) };
                    let x = width - 16.0 - size.width;
                    let y = (height - size.height) / 2.0;
                    unsafe { string.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attrs)) };
                }
            }
            ContentKind::Notice | ContentKind::Error => {
                let color = if data.kind == ContentKind::Error {
                    srgba(1.0, 0.55, 0.55, 0.98)
                } else {
                    srgba(1.0, 1.0, 1.0, 0.96)
                };
                let string = NSString::from_str(&data.text);
                let attrs = text_attributes(NOTICE_SIZE, unsafe { NSFontWeightMedium }, color);
                // SAFETY: valid attributes; flipped view => point is the top-left.
                let size = unsafe { string.sizeWithAttributes(Some(&attrs)) };
                let x = (width - size.width) / 2.0;
                let y = (height - size.height) / 2.0;
                unsafe { string.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attrs)) };
            }
        }
    }

    /// The macOS floating HUD. Must be created, ticked and dropped on the main thread.
    pub struct Hud {
        panel: Retained<NSPanel>,
        view: Retained<HudView>,
        indicator: Arc<Indicator>,
        mtm: MainThreadMarker,
        visible: bool,
        applied: UiState,
        phase: f32,
        level: f32,
    }

    impl Hud {
        /// Build the hidden panel. Returns `None` when not on the main thread or
        /// if there is no screen to place it on.
        pub fn create(indicator: Arc<Indicator>) -> Option<Self> {
            let mtm = MainThreadMarker::new()?;
            let _ = NSScreen::mainScreen(mtm)?;

            // Make the process a proper (accessory) GUI app so AppKit can put a
            // window on screen from a CLI binary, without a Dock icon or focus.
            let app = NSApplication::sharedApplication(mtm);
            let _ = app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(RECORDING_WIDTH, HEIGHT));
            // NSPanel's designated initializer, called on the main thread.
            let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                rect,
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            );
            unsafe { panel.setReleasedWhenClosed(false) };
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            panel.setHasShadow(true);
            panel.setLevel(NSStatusWindowLevel);
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            panel.setIgnoresMouseEvents(true);
            panel.setHidesOnDeactivate(false);
            panel.setCanHide(false);
            panel.setMovable(false);

            let view = HudView::new(mtm, rect);
            panel.setContentView(Some(&view));

            Some(Self {
                panel,
                view,
                indicator,
                mtm,
                visible: false,
                applied: UiState::Hidden,
                phase: 0.0,
                level: 0.0,
            })
        }

        fn frame_for_width(&self, width: f64) -> Option<NSRect> {
            let screen = NSScreen::mainScreen(self.mtm)?;
            let visible = screen.visibleFrame();
            let x = visible.origin.x + (visible.size.width - width) / 2.0;
            let y = visible.origin.y + BOTTOM_MARGIN;
            Some(NSRect::new(NSPoint::new(x, y), NSSize::new(width, HEIGHT)))
        }

        fn bars(&self) -> [f32; BAR_COUNT] {
            const ENVELOPE: [f32; BAR_COUNT] = [0.46, 0.72, 0.92, 1.0, 0.92, 0.72, 0.46];
            const SPEED: [f32; BAR_COUNT] = [0.82, 1.12, 0.96, 1.30, 1.02, 1.22, 0.88];
            let amp = 0.20 + 0.80 * self.level;
            let mut bars = [0.0f32; BAR_COUNT];
            for (i, slot) in bars.iter_mut().enumerate() {
                let fi = i as f32;
                let wave_a = 0.5 + 0.5 * (self.phase * SPEED[i] + fi * 0.92).sin();
                let wave_b = 0.5 + 0.5 * (self.phase * SPEED[i] * 0.61 + fi * 1.73 + 1.1).sin();
                let wave = 0.6 * wave_a + 0.4 * wave_b;
                *slot = 4.0 + 24.0 * ENVELOPE[i] * amp * (0.22 + 0.78 * wave);
            }
            bars
        }

        /// Take the panel off screen before the daemon exits.
        pub fn shutdown(&mut self) {
            if self.visible {
                self.panel.orderOut(None);
                self.visible = false;
            }
        }

        /// Advance the animation and sync the panel with the shared indicator.
        pub fn tick(&mut self) {
            let state = self.indicator.state();
            if state == UiState::Hidden {
                if self.visible {
                    self.panel.orderOut(None);
                    self.visible = false;
                    self.applied = UiState::Hidden;
                }
                return;
            }

            let changed = state != self.applied;
            let recording = matches!(state, UiState::Recording { .. });
            if !changed && !recording {
                return; // a notice: already drawn, just wait for expiry
            }

            let mut width = RECORDING_WIDTH;
            let data = match &state {
                UiState::Recording { label } => {
                    self.phase = (self.phase + 0.19) % (std::f32::consts::TAU * 64.0);
                    let target = self.indicator.level();
                    self.level += (target - self.level) * 0.35;
                    DrawData {
                        kind: ContentKind::Recording,
                        bars: self.bars(),
                        text: label.clone(),
                    }
                }
                UiState::Notice { text, error } => {
                    let measured = measure_text(text, NOTICE_SIZE, unsafe { NSFontWeightMedium });
                    width = (measured.width + 44.0).clamp(RECORDING_WIDTH, MAX_NOTICE_WIDTH);
                    DrawData {
                        kind: if *error {
                            ContentKind::Error
                        } else {
                            ContentKind::Notice
                        },
                        bars: [0.0; BAR_COUNT],
                        text: text.clone(),
                    }
                }
                UiState::Hidden => unreachable!(),
            };

            if changed {
                if let Some(frame) = self.frame_for_width(width) {
                    self.panel.setFrame_display(frame, false);
                }
                self.view.setFrame(NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(width, HEIGHT),
                ));
                self.applied = state;
            }
            self.view.set_data(data);
            if !self.visible {
                self.panel.orderFrontRegardless();
                self.visible = true;
            }
            self.panel.displayIfNeeded();
            #[cfg(debug_assertions)]
            self.debug_dump(width);
        }

        /// Development aid: `TINYTYPE_DEBUG_HUD_PNG=/path/out.png` writes the HUD's
        /// own view to a PNG (no Screen Recording permission needed) on every
        /// draw, so the indicator's appearance can be checked in debug builds.
        #[cfg(debug_assertions)]
        fn debug_dump(&self, width: f64) {
            use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRepPropertyKey};
            let Some(path) = std::env::var_os("TINYTYPE_DEBUG_HUD_PNG") else {
                return;
            };
            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, HEIGHT));
            let Some(rep) = self.view.bitmapImageRepForCachingDisplayInRect(rect) else {
                return;
            };
            self.view.cacheDisplayInRect_toBitmapImageRep(rect, &rep);
            let props = NSDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
            let Some(data) = (unsafe {
                rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props)
            }) else {
                return;
            };
            let path = NSString::from_str(&path.to_string_lossy());
            let _ = data.writeToFile_atomically(&path, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_label_uses_primary_subtag() {
        assert_eq!(Indicator::short_label("en"), "EN");
        assert_eq!(Indicator::short_label("zh-Hans"), "ZH");
        assert_eq!(Indicator::short_label("sr_latn"), "SR");
    }
}
