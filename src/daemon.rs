use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::audio::{Recorder, write_wav_16k};
use crate::catalog::{self, ResolvedLang};
use crate::config::Resolved;
use crate::hotkeys;
use crate::insert;
use crate::ipc::{self, IpcJob, Request};
use crate::models::{self, LoadedModel};
use crate::overlay::Indicator;
use crate::paths::Paths;
use crate::platform::{self, Sound};

enum Event {
    Hotkey(u32),
    Ipc(IpcJob),
}

struct Daemon {
    cfg: Resolved,
    paths: Paths,
    model: Option<LoadedModel>,
    lang_index: usize,
    recorder: Option<Recorder>,
    indicator: Arc<Indicator>,
}

impl Daemon {
    fn lang(&self) -> &ResolvedLang {
        &self.cfg.languages[self.lang_index]
    }

    fn sound(&self, kind: Sound) {
        if self.cfg.sounds {
            platform::play_sound(kind);
        }
    }

    fn start_recording(&mut self) -> Result<String> {
        match Recorder::start(self.indicator.clone()) {
            Ok(recorder) => {
                self.recorder = Some(recorder);
                self.indicator.recording(&self.lang().code);
                self.sound(Sound::Start);
                let msg = format!(
                    "recording ({}) - press again to stop",
                    catalog::language_display(&self.lang().code)
                );
                log(&msg);
                Ok(msg)
            }
            Err(e) => {
                self.sound(Sound::Error);
                self.indicator.error("Microphone unavailable");
                Err(e.context(
                    "could not start recording. Check microphone permission (System Settings → Privacy & Security → Microphone on macOS) and that an input device is available",
                ))
            }
        }
    }

    fn toggle(&mut self) -> Result<String> {
        if self.recorder.is_some() {
            let text = self.stop_and_transcribe()?;
            if text.is_empty() {
                Ok("no speech detected".into())
            } else {
                Ok(text)
            }
        } else {
            self.start_recording()
        }
    }

    fn recording_expired(&self) -> bool {
        self.recorder
            .as_ref()
            .map(|r| r.elapsed().as_secs() >= self.cfg.max_recording_secs)
            .unwrap_or(false)
    }

    fn stop_and_transcribe(&mut self) -> Result<String> {
        let Some(recorder) = self.recorder.take() else {
            bail!("not recording");
        };
        self.indicator.hide();
        let captured = recorder.stop().context("stop microphone capture")?;
        let wall_secs = captured.elapsed.as_secs_f32();
        let (pcm, truncated) = captured.into_pcm_16k(self.cfg.max_recording_secs)?;
        if truncated {
            log(&format!(
                "warning: recording reached max_recording_secs={} and was cut at {}s",
                self.cfg.max_recording_secs, self.cfg.max_recording_secs
            ));
        }
        let audio_secs = pcm.len() as f32 / tinyasr::SAMPLE_RATE as f32;
        self.sound(Sound::Stop);

        if let Some(dir) = env::var_os("TINYTYPE_DEBUG_AUDIO_DIR").filter(|v| !v.is_empty()) {
            let dir = PathBuf::from(dir);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let path = dir.join(format!("tinytype-{stamp}.wav"));
            let saved = std::fs::create_dir_all(&dir)
                .map_err(anyhow::Error::from)
                .and_then(|_| write_wav_16k(&path, &pcm));
            match saved {
                Ok(()) => log(&format!("debug audio saved: {}", path.display())),
                Err(e) => log(&format!("could not save debug audio: {e:#}")),
            }
        }

        if pcm.is_empty() {
            self.sound(Sound::Error);
            self.indicator.error("No audio captured");
            log(&format!(
                "no audio captured ({wall_secs:.1}s); microphone may be muted or denied"
            ));
            return Ok(String::new());
        }

        let lang_code = self.lang().code.clone();
        let model = self
            .model
            .as_ref()
            .ok_or_else(|| anyhow!("no model loaded"))?;
        let started = Instant::now();
        let transcript = match model.transcribe(&lang_code, self.cfg.beam, &pcm) {
            Ok(t) => t,
            Err(e) => {
                self.sound(Sound::Error);
                return Err(e);
            }
        };
        let decode_secs = started.elapsed().as_secs_f32();
        let mut inserted = transcript.clone();
        if inserted.is_empty() {
            self.sound(Sound::Error);
            self.indicator.error("No speech detected");
            log(&format!(
                "no speech detected ({audio_secs:.1}s audio, {decode_secs:.2}s processing, {lang_code})"
            ));
            return Ok(inserted);
        }
        if self.cfg.append_space {
            inserted.push(' ');
        }
        log(&format!(
            "transcribed {audio_secs:.1}s audio in {decode_secs:.2}s ({} chars, {lang_code}, {} thread{})",
            inserted.chars().count(),
            model.threads,
            if model.threads == 1 { "" } else { "s" }
        ));

        match insert::insert_text(
            &inserted,
            self.cfg.restore_clipboard,
            self.cfg.restore_clipboard_delay_ms,
        ) {
            Ok(report) => {
                if report.clipboard_restored {
                    log("pasted into the active app");
                } else {
                    log(&format!(
                        "pasted into the active app ({})",
                        report
                            .note
                            .unwrap_or_else(|| "clipboard not restored".into())
                    ));
                }
            }
            Err(e) => {
                self.sound(Sound::Error);
                self.indicator
                    .error("Not pasted — transcript is on the clipboard");
                log(&format!("could not paste: {e:#}"));
                return Err(e);
            }
        }
        Ok(inserted)
    }

    fn cycle_language(&mut self) -> Result<String> {
        if self.recorder.is_some() {
            bail!("cannot switch language while recording; stop or cancel first");
        }
        if self.cfg.languages.len() < 2 {
            let code = self.lang().code.clone();
            let display = catalog::language_display(&code);
            self.indicator.notice(format!("Only {display} configured"));
            log(&format!(
                "only one language is configured ({display}); add another to `languages` in {} and restart the daemon",
                self.paths.config_file.display()
            ));
            return Ok(code);
        }
        let next = (self.lang_index + 1) % self.cfg.languages.len();
        self.switch_language(next)
    }

    fn set_language(&mut self, raw: &str) -> Result<String> {
        if self.recorder.is_some() {
            bail!("cannot switch language while recording; stop or cancel first");
        }
        let target = catalog::resolve_lang(raw)?;
        let Some(index) = self
            .cfg
            .languages
            .iter()
            .position(|l| l.code == target.code)
        else {
            let configured = self
                .cfg
                .languages
                .iter()
                .map(|l| l.code.as_str())
                .collect::<Vec<_>>();
            let mut example = configured.clone();
            example.push(target.code.as_str());
            bail!(
                "language `{}` is not enabled in config; languages = [{}]\n\
                 add `{}` to `languages` in {} (for example `languages = {:?}`), then restart the daemon",
                target.code,
                configured.join(", "),
                target.code,
                self.paths.config_file.display(),
                example
            );
        };
        self.switch_language(index)
    }

    fn switch_language(&mut self, new_index: usize) -> Result<String> {
        let target = self.cfg.languages[new_index].clone();
        if new_index == self.lang_index && self.model.is_some() {
            return Ok(target.code);
        }
        let threads = models::effective_threads(self.cfg.threads);
        log(&format!(
            "switching language to {}: unloading old model, loading {}…",
            catalog::language_display(&target.code),
            target.model.file
        ));

        // Drop the old model FIRST: the whole point of explicit language selection
        // is that only one language package is resident at a time.
        self.model = None;
        match LoadedModel::load(&self.paths, &target, threads) {
            Ok(model) => {
                self.model = Some(model);
                self.lang_index = new_index;
                let display = catalog::language_display(&target.code);
                self.indicator.notice(display.clone());
                let msg = format!("language: {display}");
                log(&msg);
                Ok(target.code)
            }
            Err(e) => {
                self.indicator
                    .error(format!("Could not load {}", target.code));
                // Restore the previous language if we can, so a missing download
                // does not leave a running-but-useless daemon.
                let old = self.cfg.languages[self.lang_index].clone();
                match LoadedModel::load(&self.paths, &old, threads) {
                    Ok(model) => {
                        self.model = Some(model);
                        log(&format!(
                            "could not load {}; kept {}",
                            target.model.file,
                            catalog::language_display(&old.code)
                        ));
                    }
                    Err(_) => {
                        log("could not reload the previous language either; run `tinytype doctor`");
                    }
                }
                Err(e)
            }
        }
    }

    fn language_summary(&self) -> String {
        let langs = self
            .cfg
            .languages
            .iter()
            .map(|l| format!("{} [{}]", catalog::language_display(&l.code), l.model.file))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "current: {}\navailable: {langs}",
            catalog::language_display(&self.lang().code)
        )
    }

    fn status(&self) -> String {
        let threads = self.model.as_ref().map(|m| m.threads).unwrap_or(0);
        let state = match &self.recorder {
            Some(r) => format!("recording ({:.1}s)", r.elapsed().as_secs_f32()),
            None => "idle".to_string(),
        };
        let model_line = match &self.model {
            Some(m) => format!("{} (loaded, {threads} threads)", m.info.file),
            None => "none loaded".to_string(),
        };
        let cycle = match &self.cfg.cycle {
            Some(c) => format!("{} ({})", c.spec, hotkeys::pretty(&c.spec)),
            None => "disabled".to_string(),
        };
        let accessibility = if platform::accessibility_trusted() {
            "ok"
        } else {
            "MISSING (pasting will copy to clipboard only)"
        };
        format!(
            "state: {state}\n\
             language: {}\n\
             languages: {}\n\
             model: {model_line}\n\
             toggle: {} ({})\n\
             language_shortcut: {cycle}\n\
             paste: {accessibility}\n\
             models_dir: {}",
            catalog::language_display(&self.lang().code),
            self.cfg
                .languages
                .iter()
                .map(|l| l.code.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            self.cfg.toggle.spec,
            hotkeys::pretty(&self.cfg.toggle.spec),
            self.paths.models_dir.display()
        )
    }

    fn handle_request(&mut self, request: Request) -> (String, bool) {
        match request {
            Request::Toggle => match self.toggle() {
                Ok(body) => (ipc::ok(&body), false),
                Err(e) => (ipc::err(&format!("{e:#}")), false),
            },
            Request::Cancel => {
                if self.recorder.take().is_some() {
                    self.indicator.hide();
                    log("recording cancelled");
                    (ipc::ok("cancelled"), false)
                } else {
                    (ipc::ok("not recording"), false)
                }
            }
            Request::LanguageShow => (ipc::ok(&self.language_summary()), false),
            Request::LanguageNext => match self.cycle_language() {
                Ok(code) => (
                    ipc::ok(&format!("language: {}", catalog::language_display(&code))),
                    false,
                ),
                Err(e) => (ipc::err(&format!("{e:#}")), false),
            },
            Request::LanguageSet(raw) => match self.set_language(&raw) {
                Ok(code) => (
                    ipc::ok(&format!("language: {}", catalog::language_display(&code))),
                    false,
                ),
                Err(e) => (ipc::err(&format!("{e:#}")), false),
            },
            Request::Status => (ipc::ok(&self.status()), false),
            Request::Quit => {
                if self.recorder.take().is_some() {
                    log("discarding active recording on quit");
                }
                self.indicator.hide();
                (ipc::ok("bye"), true)
            }
        }
    }
}

fn log(message: &str) {
    eprintln!("tinytype: {message}");
}

struct QuitOnDrop(Arc<AtomicBool>);
impl Drop for QuitOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Run the daemon. The calling thread owns the global hotkey manager and pumps
/// native events (the Carbon event queue on macOS, a Win32 message queue on
/// Windows); the worker thread owns models, microphone state and the IPC server.
pub fn run(cfg: Resolved, paths: Paths) -> Result<()> {
    let toggle_hotkey = cfg.toggle.hotkey;
    let toggle_spec = cfg.toggle.spec.clone();
    let toggle_pretty = hotkeys::pretty(&cfg.toggle.spec);
    let cycle = cfg.cycle.clone();
    let indicator = Indicator::new();
    let worker_indicator = indicator.clone();

    // The HUD lives on this (the main) thread, which also drives the native
    // event loop below. Creating it first initializes AppKit before any events.
    let mut hud = if cfg.indicator {
        crate::overlay::Hud::create(indicator.clone())
    } else {
        None
    };

    // When launchd starts us from inside tinytype.app, ask macOS to register
    // tinytype.app in the Accessibility list and show its permission alert.
    // (From a terminal this would register the terminal instead, so only do it
    // for the bundled service.)
    if !platform::accessibility_trusted()
        && platform::running_from_app_bundle()
        && env::var_os("TINYTYPE_SERVICE").is_some()
    {
        let _ = platform::prompt_accessibility();
    }

    let manager = GlobalHotKeyManager::new().context(
        "could not initialize the global hotkey manager (on Linux, is DISPLAY set for X11?)",
    )?;
    manager.register(toggle_hotkey).with_context(|| {
        format!(
            "could not register toggle shortcut `{toggle_spec}` ({toggle_pretty}); another app may already own it — change `hotkey` in the config"
        )
    })?;
    if let Some(ref c) = cycle {
        manager.register(c.hotkey).with_context(|| {
            format!(
                "could not register language shortcut `{}` ({}); another app may already own it — change `language_hotkey` in the config",
                c.spec,
                hotkeys::pretty(&c.spec)
            )
        })?;
    }
    let (tx, rx) = mpsc::channel::<Event>();
    let hotkey_tx = tx.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            let _ = hotkey_tx.send(Event::Hotkey(event.id));
        }
    }));

    let quit = Arc::new(AtomicBool::new(false));
    let worker_quit = quit.clone();
    let worker = thread::Builder::new()
        .name("tinytype-worker".into())
        .spawn(move || -> Result<()> {
            let _guard = QuitOnDrop(worker_quit);
            worker_main(cfg, paths, rx, tx, worker_indicator)
        })
        .context("spawn daemon worker")?;

    while !quit.load(Ordering::Relaxed) {
        platform::pump_once();
        if let Some(hud) = hud.as_mut() {
            hud.tick();
        }
    }

    let result = match worker.join() {
        Ok(r) => r,
        Err(_) => Err(anyhow!("daemon worker thread stopped unexpectedly")),
    };
    if let Some(mut hud) = hud {
        hud.shutdown();
    }

    // Explicitly release the hotkeys before returning to the caller / process exit.
    if let Some(c) = cycle {
        let _ = manager.unregister(c.hotkey);
    }
    let _ = manager.unregister(toggle_hotkey);
    let _ = manager;
    result
}

fn worker_main(
    cfg: Resolved,
    paths: Paths,
    rx: mpsc::Receiver<Event>,
    tx: Sender<Event>,
    indicator: Arc<Indicator>,
) -> Result<()> {
    // The control socket hands jobs to this worker through its own channel, so
    // blocking socket waits never stall the main event loop.
    let (ipc_tx, ipc_rx) = mpsc::channel::<IpcJob>();
    thread::Builder::new()
        .name("tinytype-ipc-bridge".into())
        .spawn(move || {
            while let Ok(job) = ipc_rx.recv() {
                if tx.send(Event::Ipc(job)).is_err() {
                    break;
                }
            }
        })
        .context("spawn control socket bridge")?;
    let _server = ipc::start_server(ipc_tx, &paths.socket_file)?;

    if !platform::accessibility_trusted() {
        log(
            "warning: Accessibility permission is missing; dictation will copy text to the clipboard instead of pasting.",
        );
        log(&platform::permission_help());
    }

    let lang_index = cfg
        .languages
        .iter()
        .position(|l| l.code == cfg.language.code)
        .unwrap_or(0);
    let start_lang = cfg.languages[lang_index].clone();
    let threads = models::effective_threads(cfg.threads);
    log(&format!(
        "loading {} for {} ({} thread{})…",
        start_lang.model.file,
        catalog::language_display(&start_lang.code),
        threads,
        if threads == 1 { "" } else { "s" }
    ));
    let t0 = Instant::now();
    let model = LoadedModel::load(&paths, &start_lang, threads)?;
    log(&format!(
        "model ready in {:.2}s",
        t0.elapsed().as_secs_f32()
    ));

    let mut daemon = Daemon {
        cfg,
        paths,
        model: Some(model),
        lang_index,
        recorder: None,
        indicator,
    };

    let toggle_id = daemon.cfg.toggle.hotkey.id();
    let cycle_id = daemon.cfg.cycle.as_ref().map(|c| c.hotkey.id());
    let cycle_text = daemon
        .cfg
        .cycle
        .as_ref()
        .map(|c| format!("{} ({})", c.spec, hotkeys::pretty(&c.spec)))
        .unwrap_or_else(|| "disabled".into());
    log(&format!(
        "ready — toggle: {} ({}) | language: {cycle_text} | languages: {}",
        daemon.cfg.toggle.spec,
        hotkeys::pretty(&daemon.cfg.toggle.spec),
        catalog::language_display(&daemon.lang().code)
    ));

    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Event::Hotkey(id)) => {
                let result = if id == toggle_id {
                    daemon.toggle().map(|_| ())
                } else if Some(id) == cycle_id {
                    daemon.cycle_language().map(|_| ())
                } else {
                    continue;
                };
                if let Err(e) = result {
                    log(&format!("error: {e:#}"));
                }
            }
            Ok(Event::Ipc(job)) => {
                let (reply, should_quit) = daemon.handle_request(job.request);
                let _ = job.reply.send(reply);
                if should_quit {
                    log("shutting down");
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if daemon.recording_expired() {
                    log(&format!(
                        "recording reached max_recording_secs={}, stopping automatically",
                        daemon.cfg.max_recording_secs
                    ));
                    if let Err(e) = daemon.stop_and_transcribe() {
                        log(&format!("error: {e:#}"));
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}
