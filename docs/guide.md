# tinytype — full guide

Everything about installing, configuring and running tinytype. For the short overview see the [README](../README.md).

## Installation

### macOS (prebuilt binary)

```sh
curl -fsSL https://raw.githubusercontent.com/vipinbathaw/tinytype/main/install.sh | sh
```

Installs the latest release binary from GitHub Releases into `~/.local/bin` (Apple Silicon and Intel builds). Override the repo, version or install directory with `TINYTYPE_REPO`, `TINYTYPE_VERSION` or `TINYTYPE_BIN_DIR`, or inspect [`install.sh`](../install.sh) first.

Then run `tinytype setup` to create the default config, download the English package (`en-ru-uk.tzf`, ~33 MB compressed) plus the shared VAD model (~2 MB), and run diagnostics.

### From source (macOS, Linux, Windows)

Prerequisites: Rust 1.85+ (stable), `curl`, and a C toolchain/linker. On macOS install the Xcode command line tools. On Debian/Ubuntu Linux install `pkg-config libasound2-dev` (needed by `cpal`).

```sh
git clone https://github.com/vipinbathaw/tinytype.git
cd tinytype
cargo install --path . --locked    # builds the release binary into ~/.cargo/bin
```

`rustup` puts `~/.cargo/bin` on your `PATH` in new login shells. Then run `tinytype setup`.

See [Platform support](#platform-support) for the current status of each OS.

## Set up permissions (macOS)

macOS requires two permissions for the full experience:

| Permission | Why | If missing |
| --- | --- | --- |
| **Accessibility** | tinytype presses Cmd+V in the focused app | The transcript is copied to the clipboard instead of pasted |
| **Microphone** | tinytype records from your default input device | Recording captures silence |

macOS grants permissions to a *responsible app*, not to a command, so which app you enable depends on how tinytype runs:

| How tinytype runs | Enable in System Settings | Notes |
| --- | --- | --- |
| `tinytype service install` (recommended) | **tinytype** (`~/Applications/tinytype.app`) | Permissions apply only to tinytype, not your terminal. The service shows an Accessibility prompt when it first starts. |
| `tinytype daemon` in a terminal | Your terminal app (Ghostty, Terminal, iTerm, VS Code, …) | Covers every process started from that terminal, and survives rebuilding tinytype. |

Open the panes with `tinytype doctor --open`.

- **Accessibility:** System Settings → Privacy & Security → Accessibility.
  - With the service, enable **tinytype**. The daemon calls the macOS Accessibility prompt API on first start, which registers tinytype in the list and shows the “tinytype would like to control this computer” alert. If you missed the alert, click `+` in the list and choose `~/Applications/tinytype.app`. tinytype re-checks Accessibility at paste time, so no restart is needed after toggling.
  - With a foreground daemon, enable your terminal app instead.
  - `tinytype doctor` checks Accessibility for the process running it (usually your terminal) and, when the daemon is running, also checks the daemon's own `paste:` state. It fails with `[!!]` if the running daemon cannot paste, even when your terminal is trusted. `tinytype status` prints the daemon's view directly.
- **Microphone:** the first recording triggers a prompt for the app running the daemon (tinytype with the service; your terminal otherwise). If you dismissed it, enable it under System Settings → Privacy & Security → Microphone.
- **Stale entries after updating or reinstalling:** Accessibility grants are tied to the code signature. Cargo builds are ad-hoc signed, so a new build changes the hash; macOS can keep a `tinytype` row switched on that no longer matches the new `tinytype.app`. Real users can hit this after updating releases too. Toggling is often not enough — remove the `tinytype` row with `−` and re-add `~/Applications/tinytype.app`, or reset the permission and let the service prompt again:
  ```sh
  # ~/Applications/tinytype.app must exist (run service install first if needed)
  tccutil reset Accessibility dhokla.tinytype.app
  tccutil reset Microphone dhokla.tinytype.app
  launchctl kickstart -k gui/$(id -u)/dhokla.tinytype.daemon
  ```
  Then enable **tinytype** in the prompt or System Settings. If you run from a terminal instead, just re-toggle that terminal app (its signature rarely changes). Developer ID-signed releases would avoid the reset on updates.

Check everything at any time:

```sh
tinytype doctor
```

## Run the daemon

For normal use, install the start-at-login service (macOS):

```sh
tinytype service install     # builds ~/Applications/tinytype.app, starts now and at every login
tinytype service status
```

On macOS this builds and ad-hoc signs a minimal `tinytype.app` in `~/Applications` (bundle ID `dhokla.tinytype.app`, `LSUIElement` so it has no Dock icon, waveform icon, microphone usage description), writes `~/Library/LaunchAgents/dhokla.tinytype.daemon.plist`, and loads it with `launchctl`. The agent runs the bundled executable directly, so macOS attributes Accessibility and Microphone permissions to **tinytype** instead of your terminal. `tinytype service uninstall` stops the agent and removes both the plist and the app bundle.

For development, run it in the foreground instead:

```sh
tinytype daemon
```

The daemon owns the global shortcuts, the loaded model, the microphone and the local control socket. Logs from the LaunchAgent go to `~/.local/share/tinytype/tinytype.log`.

## Dictate

- Press **⌥Space** (`alt+space`) to start recording. You hear a short Tink and, on macOS, a small floating pill with an animated waveform and the active language badge appears at the bottom center of the screen.
- Speak.
- Press **⌥Space** again to stop. The pill disappears, you hear a short Pop, and a moment later the text is pasted into the app that has focus.
- Press **⌥⇧Space** (`alt+shift+space`) to cycle between the configured languages. A short notice shows the new language, and the next recording uses it.

The indicator never takes focus and ignores mouse events. Timed notices also report language switches, "No speech detected", microphone errors and paste failures. On Windows and Linux there is no HUD yet; sounds, `tinytype status` and the daemon log are the feedback.

The active language always starts at `language` in the config on daemon start; runtime switches are not persisted.

To stop the daemon: `tinytype quit` (or `tinytype service uninstall` if it was installed as a service).

---

## Commands

```
tinytype [--config PATH] <command>
```

| Command | Description |
| --- | --- |
| `daemon` | Run the dictation daemon in the foreground. |
| `toggle` | Ask the daemon to start or stop recording. Prints the transcript (or status) when stopping. |
| `cancel` | Discard an in-progress recording without transcribing. |
| `language` | Show the current and configured languages. |
| `language next` | Cycle to the next configured language. |
| `language <code>` | Switch to a language from `languages` in your config (also accepts `language set <code>`). |
| `status` | Show daemon state, language, loaded model, shortcuts, permission state and models directory. |
| `quit` | Ask the daemon to quit cleanly. |
| `setup` | Create the default config if needed, download models for every configured language, then run `doctor`. |
| `models list` | List all supported language codes, model packages and approximate download sizes. |
| `models install [LANG...]` | Download models for the given languages (default: your configured languages). Explicit `LANG...` are added to `languages` in your config automatically and, when the service is running, the service is restarted. `--force` re-downloads. |
| `models status` | Show which packages your config needs and whether they are installed. |
| `config path` | Print the config file path. |
| `config show` | Print the config file (creating the default file if missing). |
| `config init [--force]` | Write a fresh commented default config. |
| `doctor [--open]` | Check config, models (including loading them), microphone and permissions. `--open` opens the relevant macOS privacy panes. |
| `transcribe <WAV> [--lang CODE] [--beam N]` | Transcribe an audio file offline and print the text. Useful for testing a model without recording. 8/16/24/32-bit PCM or 32-bit float WAV, any channel count/rate. |
| `service install\|uninstall\|status` | Start-at-login integration: on macOS builds and runs `~/Applications/tinytype.app` via LaunchAgent `dhokla.tinytype.daemon`; on Linux a systemd user unit; on Windows `install` prints Task Scheduler guidance. |

`toggle`, `cancel`, `language`, `status` and `quit` talk to the running daemon over a local control socket, so they also work as custom desktop shortcuts (which is the Wayland workaround, see below).

Environment variables:

- `TINYTYPE_CONFIG` — config file path (overridden by `--config`).
- `TINYTYPE_DEBUG_AUDIO_DIR` — if set, the daemon writes every finished recording as `tinytype-<timestamp>.wav` (16 kHz mono) into this directory. Debugging aid.
- `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_RUNTIME_DIR` — honored on Unix as described below.

---

## Configuration

Default config path: `~/.config/tinytype/config.toml` (`$XDG_CONFIG_HOME/tinytype/config.toml`), Windows `%APPDATA%\tinytype\config.toml`. It is created automatically on first use.

```toml
# tinytype — tiny, local dictation powered by tinyasr
# Any tinyasr language can go here; run `tinytype models list` for codes and packages.
# The language shortcut cycles this list in order.
languages = ["en"]

# Starting language. Defaults to the first entry above. Runtime switches are not persisted.
# Example for English + Hindi: languages = ["en", "hi"] and language = "hi"
# language = "en"

# Global shortcuts. Modifiers: ctrl, alt (option), shift, cmd/super, or "mod" (Cmd on macOS, Ctrl elsewhere).
# Keys: a-z, 0-9, space, enter, tab, escape, f1-f24, arrows, punctuation names.
# Set language_hotkey to "none" to disable cycling.
hotkey = "alt+space"
language_hotkey = "alt+shift+space"

# Paste behavior: clipboard + paste, then restore the previous text/image clipboard.
restore_clipboard = true
restore_clipboard_delay_ms = 250
append_space = false

# Recognition. threads = 0 uses the performance cores (macOS) or up to 4 threads.
beam = 4
threads = 0

# Small system sounds for start / stop / error.
sounds = true

# Floating recording wave (macOS) and language-switch notices.
indicator = true

# A forgotten recording stops and transcribes automatically after this many seconds.
max_recording_secs = 300
```

| Key | Default (macOS) | Default (Windows/Linux) | Notes |
| --- | --- | --- | --- |
| `languages` | `["en"]` | same | Ordered list of language codes; the language shortcut cycles it. Must contain at least one code. Duplicates are ignored. |
| `language` | first entry | first entry | Starting language; must be listed in `languages`. |
| `hotkey` | `"alt+space"` | `"ctrl+alt+space"` | Global start/stop shortcut. |
| `language_hotkey` | `"alt+shift+space"` | `"ctrl+alt+shift+space"` | Global cycle shortcut; `"none"` (or empty/`off`/`disabled`) disables it. Cannot equal `hotkey`. |
| `restore_clipboard` | `true` | same | Put the previous text/image clipboard back after pasting. |
| `restore_clipboard_delay_ms` | `250` | same | Wait before restoring (0–5000). Raise it if your target app reads the clipboard slowly. |
| `append_space` | `false` | same | Append a trailing space to inserted text. |
| `beam` | `4` | same | Beam width for the full-context pass (1–8; 1 = greedy). |
| `threads` | `0` | same | `0` = auto: performance cores on macOS (4 on an M1 Air), otherwise about half the cores clamped to 1–4. Max 64. |
| `sounds` | `true` | same | Start/stop/error cues: `afplay` on macOS, `MessageBeep` on Windows, `canberra-gtk-play` best-effort on Linux. Failures are ignored. |
| `indicator` | `true` | same | Floating waveform while recording and brief notices (macOS only for now). |
| `max_recording_secs` | `300` | same | 5–3600. A recording still running at this limit stops and transcribes automatically. |

Unknown keys are rejected (so typos are caught). Shortcuts are parsed case-insensitively: modifiers `ctrl`/`control`/`ctl`, `alt`/`opt`/`option`, `shift`, `cmd`/`command`/`super`/`meta`/`win`, `mod`; keys `a`–`z`, `0`–`9`, `space`, `enter`, `tab`, `escape`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, arrows, `f1`–`f24`, `minus`, `equal`, `comma`, `period`, `slash`, `backslash`, `semicolon`, `quote`, `backquote`, `bracketleft`, `bracketright`, `printscreen`, `pause`, `capslock`.

Config changes take effect when the daemon restarts (`tinytype quit` then start again, or `launchctl kickstart -k gui/$(id -u)/dhokla.tinytype.daemon`).

---

## Languages and models

tinytype uses tinyasr's explicit-language mode: you pick the language, so only that language's package is downloaded and loaded. tinyasr ships **95 language codes in 37 packages** (run `tinytype models list` for the full table). English is the only language downloaded by default.

| Code | Package | Notes |
| --- | --- | --- |
| `en` | `en-ru-uk.tzf` (33.4 MB download) | English, Russian, Ukrainian. English lives only in this package. |
| `hi` | `hi-mr-ur.tzf` (31.8 MB download) | Hindi, Marathi, Urdu. `hi` keeps inline English words and uses `.` for sentence ends; use `hi-Deva` for pure Devanagari with `।`. |

Adding Hindi (or any other language), for example:

```toml
# ~/.config/tinytype/config.toml
languages = ["en", "hi"]
```

```sh
tinytype models install hi      # downloads hi-mr-ur.tzf, enables hi in config, restarts the service
```

Installing a language explicitly from the CLI is treated as opting in to use it: `tinytype models install hi` appends `hi` to `languages` in `~/.config/tinytype/config.toml` (comments and formatting are preserved) and, if the macOS LaunchAgent service is running, restarts it automatically so the language shortcut picks up the new list. If you are running a foreground `tinytype daemon`, it cannot be restarted from another terminal, so the command prints the one restart step. Running `tinytype models install` with no arguments only downloads models for languages already in your config; if a running service has an outdated language list (for example after you edited the config by hand), it restarts it too. After that, press the language shortcut (or run `tinytype language hi`) to switch. With only one language configured, the shortcut shows a notice and the daemon log explains how to add another. Another example, Japanese:

```toml
languages = ["en", "hi", "ja"]
```

```sh
tinytype models install ja
```

Details:

- Every language needs the shared VAD model `silero_vad.onnx` (~2 MB compressed), downloaded automatically by `models install`.
- Models are downloaded with the system `curl` from `raw.githubusercontent.com/dkaraush/tinyasr/ded454fb883c967cbb970a866170ada4b7f85fc9/models/<file>.gz`, gzip-unpacked, and stored in the data directory (`~/.local/share/tinytype/models` on macOS/Linux, `%LOCALAPPDATA%\tinytype\models` on Windows). The revision is pinned in `src/models.rs` to match the vendored tinyasr source.
- Base aliases work where a package has variants: `zh` → `zh-Hans`, `no` → `no-Bokmål`, `nn` → `no-Nynorsk`, `uz` → `uz-Latn`, `ku` → `ku-Kurmanji`, `kmr` → `ku-Kurmanji`, `ckb` → `ku-Sorani`. Exact codes (for example `zh-Hant`, `hi-Deva`, `sr_latn`) select a specific variant.
- Languages that share a package download it once; switching between them reloads the same file.
- `tinytype transcribe file.wav --lang xx` works with any language whose package is installed, even if it is not in your config.

---

## How it works

1. **Record quietly.** `toggle` (or the hotkey) starts capture from the default input device via `cpal` at its native rate and format. Channels are downmixed to mono; nothing is transcribed while you speak. The HUD reads a smoothed RMS level from the audio callback.
2. **Stop and convert.** On the second press, capture stops and the whole recording is resampled to 16 kHz mono with tinyasr's windowed-sinc resampler. If the recording reached `max_recording_secs` it is cut at the limit.
3. **Full-context pass.** tinyasr runs its VAD and decoder over the complete recording, then a higher-accuracy full-context second pass with the configured beam width. Words are joined exactly like the upstream web demo. The daemon stays idle and quiet until you stop.
4. **Paste once.** The transcript is placed on the clipboard and Cmd+V (macOS) / Ctrl+V (Windows, Linux) is sent to the focused app via `enigo`. After `restore_clipboard_delay_ms`, the previous clipboard is restored **only if the clipboard still contains the transcript**.

Measured on the development machine (Apple M1, 4 performance cores): 6.1 s English → 0.09 s decode; 7.6 s Hindi → 0.12 s decode; 6.7 s end-to-end microphone recording → 0.11 s decode; model load ~0.12–0.16 s; release binary ~2.5 MB. Memory (release daemon after model load, `footprint`): ~69 MB physical footprint, ~95 MB peak across transcription and language switches — this varies by language package and platform.

### Architecture

- `src/main.rs` — clap CLI; daemon/client/service commands.
- `src/daemon.rs` — main thread owns the global hotkey manager, pumps native events and drives the HUD; a worker thread owns the model, recorder, and control-socket jobs.
- `src/overlay.rs` — shared indicator state plus the macOS `NSPanel` HUD: a non-activating floating pill that draws an RMS-driven waveform and timed notices.
- `src/audio.rs`, `src/models.rs` — capture, resampling, model download/load, transcription and word joining.
- `src/insert.rs` — clipboard + paste + restore.
- `src/platform.rs` — macOS Carbon event-queue pump (`ReceiveNextEvent` + `SendEventToEventTarget`) and Accessibility check, Win32 message pump and `MessageBeep`, Linux sleep/sounds.
- `src/ipc.rs` — newline request/reply over a 0600 Unix socket (`$XDG_RUNTIME_DIR/tinytype.sock` or the data directory on Unix; `127.0.0.1:47823` on Windows).
- `src/config.rs`, `src/hotkeys.rs`, `src/catalog.rs`, `src/paths.rs`, `src/service.rs`.

Only one model is resident at a time: switching language drops the old `tinyasr::Models` before loading the new package.

---

## Limitations and caveats

- **Platforms.** macOS has been runtime-tested on both Apple Silicon and Intel. Windows and Linux compile and pass unit tests in CI, but have not been run by the maintainer yet and have no prebuilt binaries; build from source and expect rough edges.
- **HUD is macOS-only.** Windows and Linux currently have no visual indicator (sounds, `tinytype status` and logs only). `indicator = true` is accepted on all platforms; the setting simply has no effect off macOS for now.
- **No menu bar app, tray icon or settings UI.** Everything is configured in `config.toml` or via the CLI. The HUD is the only on-screen UI.
- **Explicit language only.** There is no auto-detect in this version. tinyasr's language-ID model (tinylid) is not downloaded; auto-detect can be added later.
- **Clipboard restoration is best-effort.** Only plain text and images (RGBA) are preserved. Files/Finder copies, rich text, HTML, and custom formats are not; if the previous clipboard holds only unsupported data, it is left replaced by the transcript (so you can still paste it). If another app or clipboard manager overwrites the clipboard during the paste, tinytype leaves the new contents alone.
- **Paste race.** If the focused app reads the clipboard later than `restore_clipboard_delay_ms` (rare; slow remote desktops or very busy apps), it may paste the restored old clipboard instead. Increase the delay for such apps.
- **No Accessibility permission = no paste.** The transcript is copied to the clipboard, the HUD/CLI/log report it, and the error is returned. That is the designed fallback.
- **Hotkey conflicts.** If another app already owns the shortcut, the daemon exits with an explanatory error; pick another combination in the config.
- **Languages and combos on macOS laptops.** The default ⌥Space can conflict with input-source switching if you enabled that system shortcut; change `hotkey` in the config.
- **Runtime language switches reset on restart.** The starting language is always the config's `language` (or the first entry).

---

## Platform support

| Platform | Status | HUD | Notes |
| --- | --- | --- | --- |
| macOS (Apple Silicon) | Runtime-tested | Yes | Reference platform. |
| macOS (Intel) | Runtime-tested | Yes | Tested on an Intel MacBook; cross-compiled locally by `scripts/release.sh`. |
| Linux (X11) | Untested; build from source | No | Needs ALSA dev files to build. |
| Windows | Untested; build from source | No | Hotkeys, clipboard, IPC are implemented but unverified. |

### macOS

- Runtime-tested on macOS 26.7.1 (Apple Silicon) and on an Intel MacBook.
- Accessibility is required for synthetic Cmd+V; without it, text goes to the clipboard only.
- The HUD is a borderless, non-activating `NSPanel` at status-window level, joins all spaces (including full-screen apps), ignores mouse events and never steals focus. It is drawn with AppKit from the main thread's event loop.
- `service install` builds and ad-hoc signs `~/Applications/tinytype.app` (bundle ID `dhokla.tinytype.app`), writes `~/Library/LaunchAgents/dhokla.tinytype.daemon.plist`, and loads it with `launchctl bootstrap gui/<uid>`. The agent runs the bundle executable with `--config <your config> daemon`, restarts on failure, and appends to `~/.local/share/tinytype/tinytype.log`. It replaces the old `dev.tinytype.daemon` agent if present. Because launchd starts the bundle directly, macOS shows and stores permission entries as **tinytype** (not your terminal); the daemon asks macOS to show its Accessibility prompt at startup when untrusted. The first recording triggers the Microphone prompt with the bundle's usage description.
- `service uninstall` stops and removes the agent, the app bundle, and any legacy `dev.tinytype.daemon` plist; it leaves config, models and logs in place.
- Start-at-login is optional; running `tinytype daemon` in a terminal works too, using the terminal's permissions.

### Linux (X11, untested)

- Compile-checked and unit-tested in CI, but not runtime-tested yet. Build from source (instructions above); runtime behavior is unverified.
- Building needs ALSA development files for `cpal` (for example `libasound2-dev` and `pkg-config` on Debian/Ubuntu, `alsa-lib-devel` on Fedora) and a C compiler.
- Config/data follow XDG: `~/.config/tinytype/config.toml`, `~/.local/share/tinytype`, and the socket lives in `$XDG_RUNTIME_DIR/tinytype.sock` if set (otherwise in the data directory).
- Global hotkeys and pasting target X11 (or XWayland under a Wayland session). `enigo` is built with its pure-Rust X11 backend.
- **Wayland:** native Wayland compositors do not expose global hotkeys to applications. Workaround: run the daemon headless (or via `tinytype service install`, the systemd user unit), and bind your desktop environment's custom shortcuts to `tinytype toggle` and `tinytype language next`. Those commands talk to the daemon over the local socket, so the desktop's shortcut handler does not need to be an X11 client. Pasting into native Wayland apps also depends on XWayland/compositor focus behavior and may be unreliable; clipboard fallback still works.
- `canberra-gtk-play` is used for sounds if present; failures are ignored.

### Windows (untested)

- Compile-checked and unit-tested in CI, but not runtime-tested yet. Build from source; runtime behavior is unverified.
- Global hotkeys use Win32 `RegisterHotKey` with a message pump on the main thread; defaults are `ctrl+alt+space` and `ctrl+alt+shift+space`.
- Config lives in `%APPDATA%\tinytype\config.toml`; data and models in `%LOCALAPPDATA%\tinytype`.
- The control channel uses TCP on `127.0.0.1:47823` (loopback only).
- Paste uses Ctrl+V via `enigo`; clipboard restoration is the same text/image logic as macOS.
- `tinytype service install` currently prints manual Task Scheduler instructions instead of creating a task: create a task at logon running `"<path>\tinytype.exe" daemon`.
- There is no HUD; use the start/stop sounds, `tinytype status` and the daemon log.

---

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `tinytype daemon is not running` | Start `tinytype daemon`, or `tinytype service status` / check the log. |
| `could not register toggle shortcut ...` | Another app owns it; change `hotkey`/`language_hotkey` in the config and restart the daemon. |
| Hotkey does nothing and the daemon log shows nothing | On macOS, make sure the daemon is the latest build; hotkeys are delivered through the Carbon event queue. |
| Transcript is copied to the clipboard but not pasted | Run `tinytype doctor --open`: it reports the running daemon's own `paste:` state. With the service, enable **tinytype** in Accessibility. |
| `tinytype doctor` says the running daemon cannot paste, even though `tinytype` looks enabled in Accessibility | Stale entry after an update/reinstall. Remove the `tinytype` row with `−`, or run `tccutil reset Accessibility dhokla.tinytype.app` while `~/Applications/tinytype.app` exists, then `launchctl kickstart -k gui/$(id -u)/dhokla.tinytype.daemon` and enable **tinytype** in the new prompt. |
| Paste stopped working after updating or reinstalling tinytype | Ad-hoc code signatures change between builds. Remove the stale `tinytype` entry and re-add/allow it (or reset with `tccutil reset Accessibility dhokla.tinytype.app` and restart the service). |
| `tinytype models install hi` succeeded, but the language shortcut does nothing | On v0.1.2+ `models install hi` enables `hi` and restarts the service automatically. If you run a foreground daemon, restart it as instructed (`tinytype quit`, then `tinytype daemon`). With only one language configured the shortcut shows a notice instead of switching; check `tinytype status` → `languages:`. |
| `no speech detected` on every recording | Check the microphone permission and input device (`tinytype doctor`); set `TINYTYPE_DEBUG_AUDIO_DIR` to inspect what was captured. |
| Wrong text pasted after a short pause | Increase `restore_clipboard_delay_ms` (for example to 500). |
| Model missing error | `tinytype models install` (or `tinytype models install <code>`), then restart the daemon. |
| Hotkey cycles nothing | Only one language is configured, or `language_hotkey = "none"`. With one language the indicator just shows the current language. |
| No waveform appears on macOS | Check `indicator = true` in the config, the daemon log, and that you are running a release that includes the HUD. |

`TINYTYPE_DEBUG_AUDIO_DIR=/tmp/tinytype-audio tinytype daemon` saves every recording as WAV for inspection; `tinytype transcribe` can run the model on any of them.

---

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                 # unit tests (catalog, config, shortcuts, IPC parsing, word join, resampling)
cargo test -- --ignored    # also touches the real clipboard to verify snapshot/restore round-trips
cargo build --release      # ~2.5 MB stripped binary in target/release/tinytype
```

- GitHub Actions (`.github/workflows/ci.yml`) runs formatting, clippy and unit tests on Linux and Windows for pushes to `main` and pull requests. It does not build release artifacts, and it cannot exercise hotkeys, audio, clipboard or paste on headless runners. macOS is tested and built locally. Windows and Linux release binaries will only be added once they have been runtime-tested.
- Releases are built locally with `scripts/release.sh [version]`: the tag `v<version>` must exist and point at `HEAD`; the script cross-builds `aarch64-apple-darwin` and `x86_64-apple-darwin` tarballs into `dist/` and creates or updates the GitHub Release (generating notes on first creation) for `install.sh` to download.
  ```sh
  git tag -a v0.1.0 -m "tinytype v0.1.0"        # or: git tag -f -a ... to move it
  git push origin v0.1.0                         # or: git push --force origin v0.1.0
  scripts/release.sh
  ```
- HUD preview without Screen Recording permission: in a debug build, `TINYTYPE_DEBUG_HUD_PNG=/tmp/hud.png cargo run -- daemon` writes the HUD's own view to a PNG every time it redraws (`cargo run` debug binaries only; not in release).
- `assets/AppIcon.icns` (generated from `assets/icon.png`) is embedded in the binary and written into `tinytype.app` by `service install`.
- tinyasr is vendored under `vendor/tinyasr` (Rust source, `Cargo.toml`, `LICENSE`) at upstream commit `ded454fb883c967cbb970a866170ada4b7f85fc9`, so builds do not clone the upstream repository with its bundled models. Model files are fetched from the same pinned revision.

## Privacy

Audio is captured, resampled, and transcribed entirely in-process on your machine. Nothing is sent anywhere. The only network request tinytype ever makes is `curl` fetching the gzip-compressed model files listed above when you run `models install`/`setup`. Settings and models live in your user config/data directories.

## Credits and license

- [tinyasr](https://github.com/dkaraush/tinyasr) by dkaraush — speech recognition library and quantized models, Apache License 2.0. Vendored source retains its `LICENSE`; model files are downloaded from the same project.
- tinytype itself is licensed under the Apache License 2.0 (see `LICENSE`).
- Built with `cpal`, `global-hotkey`, `enigo`, `arboard`, `hound`, `clap`, `serde`, `toml`/`toml_edit`, `flate2`, `anyhow`, `objc2`/AppKit (macOS HUD), and `windows-sys`.
