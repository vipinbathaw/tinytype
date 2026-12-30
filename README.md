# tinytype

Tiny, fast, local push-to-toggle dictation for your desktop, written in Rust and powered by [tinyasr](https://github.com/dkaraush/tinyasr).

Press a shortcut, speak, press it again. A small floating waveform shows tinytype is listening; when you stop, the finished recording is transcribed on-device with tinyasr's higher-accuracy full-context pass and pasted into whichever app has focus. No audio leaves your machine. No account, no cloud, no telemetry.

![tinytype demo: press ⌥Space, speak, and the transcript is pasted into the editor](assets/demo.gif)

*⌥Space → speak → ⌥Space. The transcript lands wherever you're typing.*

- **Rust-fast:** a single ~2.5 MB native binary, ~0.1 s to transcribe 6–7 s of speech on an Apple M1, ~0.1–0.2 s to load a model.
- **Small and light:** only one language model is loaded at a time (~70 MB typical working set, ~95 MB peak observed; varies by language and platform), ~38–43 MB per language package on disk.
- **Private:** local-only; the only network access is the one-time `curl` download of model files from the pinned tinyasr revision.
- **Extensible:** explicit-language mode for any tinyasr language (95 codes in 37 packages). English is the default; add others in config.

**Status:** runtime-tested on **macOS (Apple Silicon and Intel)**. **Windows and Linux/X11** compile and pass unit tests in CI, but are not runtime-tested yet and have no prebuilt binaries (build from source). See [Platform support](docs/guide.md#platform-support).

| Platform | Status |
| --- | --- |
| macOS (Apple Silicon) | Runtime-tested |
| macOS (Intel) | Runtime-tested |
| Linux (X11) | Compiles and unit-tested in CI; not runtime-tested; no prebuilt binary (build from source) |
| Windows | Compiles and unit-tested in CI; not runtime-tested; no prebuilt binary (build from source) |

## Install

macOS, prebuilt binary (Apple Silicon and Intel):

```sh
curl -fsSL https://raw.githubusercontent.com/vipinbathaw/tinytype/main/install.sh | sh
```

Installs the latest release into `~/.local/bin`. Or build from source (macOS, Linux, Windows):

```sh
git clone https://github.com/vipinbathaw/tinytype.git
cd tinytype
cargo install --path . --locked
```

Source builds need Rust 1.85+, `curl` and a C toolchain/linker; on Debian/Ubuntu also install `pkg-config libasound2-dev`. Full install notes are in the [guide](docs/guide.md#installation).

## Quick start

```sh
tinytype setup            # create config, download the English model (~35 MB), run diagnostics
tinytype service install  # recommended: installs tinytype.app, starts at login, prompts for permissions
# or run in the foreground: tinytype daemon
```

Press **⌥Space**, speak, then press **⌥Space** again. The text is pasted into the focused app, and a small waveform pill appears at the bottom of the screen while recording.

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Start / stop recording | `alt+space` (⌥Space) | `ctrl+alt+space` |
| Cycle language | `alt+shift+space` (⌥⇧Space) | `ctrl+alt+shift+space` |

With `tinytype service install`, macOS grants permissions to **tinytype** (`~/Applications/tinytype.app`, bundle ID `dhokla.tinytype.app`), not your terminal: enable tinytype in System Settings → Privacy & Security → Accessibility when prompted (`tinytype doctor --open` opens the pane), and allow Microphone on the first recording. If you run `tinytype daemon` from a terminal instead, grant Accessibility and Microphone to that terminal app. `tinytype doctor` reports the running daemon's actual permission state; if paste works from the terminal but not the service, see [Troubleshooting](docs/guide.md#troubleshooting). Without Accessibility, the transcript is copied to the clipboard instead of pasted. Stop the daemon with `tinytype quit`.

## Configuration

Config lives at `~/.config/tinytype/config.toml` and is created on first run. The common knobs:

```toml
languages = ["en"]                  # language shortcut cycles this list
hotkey = "alt+space"                # toggle recording
language_hotkey = "alt+shift+space" # cycle languages; "none" disables
restore_clipboard = true            # put the old text/image clipboard back after pasting
indicator = true                    # floating waveform + notices (macOS)
```

Full config reference, shortcut syntax and defaults: [Configuration](docs/guide.md#configuration).

## Languages

English is the only language downloaded by default (`en-ru-uk.tzf`, which also covers Russian and Ukrainian). To add Hindi:

```toml
languages = ["en", "hi"]
```

```sh
tinytype models install hi
```

`tinytype models install hi` downloads the package, adds `hi` to `languages` in your config automatically (preserving comments), and restarts the running service so the shortcut picks it up. Foreground daemons print a one-line restart instruction instead. Then press ⌥⇧Space or run `tinytype language hi`. Any tinyasr package works: `tinytype models list` shows all 95 codes, or see [Languages and models](docs/guide.md#languages-and-models).

## Common commands

| Command | What it does |
| --- | --- |
| `tinytype setup` | Create config, download configured models, run diagnostics. |
| `tinytype daemon` | Run the daemon in the foreground. |
| `tinytype status` | Show state, language, shortcuts, permissions and loaded model. |
| `tinytype toggle` / `cancel` | Start/stop recording or discard it via the running daemon. |
| `tinytype language [next\|<code>]` | Show or switch the active language. |
| `tinytype models list\|install\|status` | Explore and download tinyasr packages. |
| `tinytype doctor [--open]` | Check config, models, microphone and permissions. |
| `tinytype service install\|uninstall\|status` | Start-at-login integration. |

The rest (`quit`, `config`, `transcribe`, env vars) is in the [full guide](docs/guide.md#commands).

## Documentation

- [Full guide](docs/guide.md) — permissions, all commands, config reference, languages, architecture and caveats.
- [Platform support](docs/guide.md#platform-support) — what is tested and what is best-effort.
- [Troubleshooting](docs/guide.md#troubleshooting) — common symptoms and fixes.
- [Development](docs/guide.md#development) — building, testing and release process.

## Development

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --release
```

tinyasr is vendored under `vendor/tinyasr` at a pinned upstream commit. macOS is tested locally, and release tarballs are built locally and uploaded with `scripts/release.sh [version]` for `install.sh` to download. Windows and Linux are not packaged yet — build from source. See [Development](docs/guide.md#development) for details.

## Privacy

Audio is captured and transcribed entirely in-process on your machine. The only network request tinytype makes is `curl` fetching the model files from the pinned tinyasr revision when you run `models install` or `setup`. Settings and models live in your user config/data directories.

## Credits and license

- [tinyasr](https://github.com/dkaraush/tinyasr) by dkaraush — speech recognition library and quantized models, Apache License 2.0. Vendored source retains its `LICENSE`; model files are downloaded from the same project.
- tinytype is licensed under the Apache License 2.0 (see [`LICENSE`](LICENSE)).
- Built with `cpal`, `global-hotkey`, `enigo`, `arboard`, `hound`, `clap`, `serde`, `toml`/`toml_edit`, `flate2`, `anyhow`, `objc2`/AppKit (macOS HUD), and `windows-sys`.
