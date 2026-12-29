mod audio;
mod catalog;
mod config;
mod daemon;
mod hotkeys;
mod insert;
mod ipc;
mod models;
mod overlay;
mod paths;
mod platform;
mod service;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

use crate::catalog::ResolvedLang;
use crate::config::{Config, Resolved};
use crate::paths::Paths;

#[derive(Parser, Debug)]
#[command(
    name = "tinytype",
    version,
    about = "Tiny, local, push-to-toggle dictation powered by tinyasr",
    long_about = "Tiny, local, push-to-toggle dictation powered by tinyasr.\n\nPress your shortcut once to record, press it again to stop. The finished recording is transcribed on-device (tinyasr full-context pass) and pasted into whichever app has focus. No audio leaves your machine."
)]
struct Cli {
    /// Config file (default: ~/.config/tinytype/config.toml or $TINYTYPE_CONFIG)
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run the dictation daemon in the foreground
    Daemon,
    /// Start or stop recording via the running daemon
    Toggle,
    /// Discard an in-progress recording without transcribing
    Cancel,
    /// Show or switch the daemon language: `language`, `language next`, `language hi`
    Language {
        /// A language code from your config, "next", or "set <code>"
        action: Vec<String>,
    },
    /// Show daemon state, language, shortcuts and model
    Status,
    /// Ask the daemon to quit cleanly
    Quit,
    /// Download models for your configured languages, then check the setup
    Setup {
        /// Re-download models even if they already exist
        #[arg(long)]
        force: bool,
    },
    /// Inspect, list and install tinyasr language packages
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
    /// Show the config path, contents, or write a fresh default config
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Check config, models, microphone and permissions
    Doctor {
        /// Open the relevant System Settings privacy panes (macOS)
        #[arg(long)]
        open: bool,
    },
    /// Transcribe a WAV file offline with the configured model (for testing)
    Transcribe {
        /// WAV file: 8/16/24/32-bit PCM or 32-bit float, any channels/rate
        file: PathBuf,
        /// Language code (defaults to the config's starting language)
        #[arg(long)]
        lang: Option<String>,
        /// Override beam width (1 = greedy, 4 = default)
        #[arg(long)]
        beam: Option<usize>,
    },
    /// Install/remove a start-at-login agent (macOS LaunchAgent, Linux systemd --user)
    Service {
        #[command(subcommand)]
        command: ServiceCommand,
    },
}

#[derive(Subcommand, Debug)]
enum ModelsCommand {
    /// Download model packages for LANG... (default: languages in your config)
    Install {
        langs: Vec<String>,
        /// Re-download even if the files already exist
        #[arg(long)]
        force: bool,
    },
    /// List all supported language codes and their model packages
    List,
    /// Show which packages needed by your config are installed
    Status,
}

#[derive(Subcommand, Debug)]
enum ConfigCommand {
    /// Print the config file path
    Path,
    /// Print the config file contents
    Show,
    /// Write a fresh default config
    Init {
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ServiceCommand {
    /// Install and start the start-at-login service
    Install,
    /// Stop and remove the start-at-login service
    Uninstall,
    /// Show whether the start-at-login service is loaded
    Status,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let paths = Paths::discover(cli.config.as_deref());

    match cli.command {
        Commands::Daemon => {
            if ipc::send_request("status", &paths.socket_file).is_ok() {
                bail!("tinytype daemon is already running (see `tinytype status`)");
            }
            let cfg = load_resolved(&paths)?;
            daemon::run(cfg, paths)
        }
        Commands::Toggle => {
            let out = ipc::send_request("toggle", &paths.socket_file)?;
            if !out.is_empty() {
                println!("{out}");
            }
            Ok(())
        }
        Commands::Cancel => {
            let out = ipc::send_request("cancel", &paths.socket_file)?;
            println!("{out}");
            Ok(())
        }
        Commands::Language { action } => {
            let words: Vec<&str> = action
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let request = match words.as_slice() {
                [] | ["show"] => "language".to_string(),
                ["next"] => "language next".to_string(),
                ["set"] => bail!("usage: tinytype language [next | <code>]"),
                ["set", code] | [code] => format!("language set {code}"),
                _ => bail!("usage: tinytype language [next | <code>]"),
            };
            let out = ipc::send_request(&request, &paths.socket_file)?;
            println!("{out}");
            Ok(())
        }
        Commands::Status => {
            let out = ipc::send_request("status", &paths.socket_file)?;
            println!("{out}");
            Ok(())
        }
        Commands::Quit => {
            let out = ipc::send_request("quit", &paths.socket_file)?;
            println!("{out}");
            Ok(())
        }
        Commands::Setup { force } => cmd_setup(&paths, force),
        Commands::Models { command } => cmd_models(&paths, command),
        Commands::Config { command } => cmd_config(&paths, command),
        Commands::Doctor { open } => cmd_doctor(&paths, open),
        Commands::Transcribe { file, lang, beam } => {
            cmd_transcribe(&paths, &file, lang.as_deref(), beam)
        }
        Commands::Service { command } => cmd_service(&paths, command),
    }
}

fn load_resolved(paths: &Paths) -> Result<Resolved> {
    let cfg = config::load_or_create(&paths.config_file)?;
    cfg.resolve()
}

fn cmd_setup(paths: &Paths, force: bool) -> Result<()> {
    let resolved = load_resolved(paths)?;
    models::install_models(paths, &resolved.languages, force)?;
    println!();
    cmd_doctor(paths, false).or_else(|e| {
        // Setup succeeded even if doctor found something to fix; report it without failing setup.
        eprintln!("setup note: {e:#}");
        Ok(())
    })
}

fn cmd_models(paths: &Paths, command: ModelsCommand) -> Result<()> {
    match command {
        ModelsCommand::Install { langs, force } => {
            let explicit = !langs.is_empty();
            let resolved: Vec<ResolvedLang> = if explicit {
                langs
                    .iter()
                    .map(|l| catalog::resolve_lang(l))
                    .collect::<Result<Vec<_>>>()?
            } else {
                load_resolved(paths)?.languages
            };
            if resolved.is_empty() {
                bail!("no languages given and none configured");
            }
            let mut codes: Vec<String> = Vec::new();
            for lang in &resolved {
                if !codes.contains(&lang.code) {
                    codes.push(lang.code.clone());
                }
            }
            let config_existed = paths.config_file.exists();
            models::install_models(paths, &resolved, force)?;
            println!("models ready in {}", paths.models_dir.display());

            // Installing a language by name from the CLI is an opt-in to use it:
            // enable it in the config automatically.
            let added = if explicit {
                if config_existed {
                    config::add_languages(&paths.config_file, &codes)?
                } else {
                    config::create_with_languages(&paths.config_file, &codes)?;
                    codes.clone()
                }
            } else {
                Vec::new()
            };
            finish_model_install(paths, &codes, &added, explicit)?;
            Ok(())
        }
        ModelsCommand::List => {
            let total_langs: usize = catalog::MODELS.iter().map(|m| m.langs.len()).sum();
            println!(
                "Supported languages: {total_langs} in {} packages (tinyasr)\n",
                catalog::MODELS.len()
            );
            println!("{:<30} {:>9}  LANGUAGE CODES", "PACKAGE", "DOWNLOAD");
            for m in catalog::MODELS {
                println!(
                    "{:<30} {:>6.1} MB  {}",
                    m.file,
                    m.download_mb,
                    m.langs.join(", ")
                );
            }
            println!(
                "\nPut codes in `languages = [\"en\", \"hi\"]` in your config, then run `tinytype models install`."
            );
            println!(
                "Base aliases work for variants too: zh -> zh-Hans, no -> no-Bokmål, uz -> uz-Latn."
            );
            Ok(())
        }
        ModelsCommand::Status => {
            let resolved = load_resolved(paths)?;
            println!("models dir: {}", paths.models_dir.display());
            let vad = models::installed_size(paths, models::VAD_FILE);
            match vad {
                Some(size) => println!("[ok] {:<28} {:.1} MB", models::VAD_FILE, size as f64 / 1e6),
                None => println!("[!!] {:<28} missing", models::VAD_FILE),
            }
            let mut seen = std::collections::HashSet::new();
            for lang in &resolved.languages {
                if !seen.insert(lang.model.file) {
                    continue;
                }
                match models::installed_size(paths, lang.model.file) {
                    Some(size) => println!(
                        "[ok] {:<28} {:.1} MB  ({})",
                        lang.model.file,
                        size as f64 / 1e6,
                        lang.model.name
                    ),
                    None => println!(
                        "[!!] {:<28} missing  ({})",
                        lang.model.file, lang.model.name
                    ),
                }
            }
            let configured_files: Vec<&str> =
                resolved.languages.iter().map(|l| l.model.file).collect();
            let extra: Vec<(&catalog::ModelInfo, u64)> = catalog::MODELS
                .iter()
                .filter(|m| !configured_files.contains(&m.file))
                .filter_map(|m| models::installed_size(paths, m.file).map(|size| (m, size)))
                .collect();
            if !extra.is_empty() {
                println!();
                println!("Installed but not enabled in your config:");
                for (model, size) in extra {
                    println!(
                        "[--] {:<28} {:.1} MB  add one of [{}] to `languages`, then restart the daemon",
                        model.file,
                        size as f64 / 1e6,
                        model.langs.join(", ")
                    );
                }
            }
            Ok(())
        }
    }
}

/// Update the running daemon after `models install` changed config/models.
fn finish_model_install(
    paths: &Paths,
    installed_codes: &[String],
    added: &[String],
    explicit: bool,
) -> Result<()> {
    if !added.is_empty() {
        println!(
            "enabled {} in {}",
            added
                .iter()
                .map(|c| format!("`{c}`"))
                .collect::<Vec<_>>()
                .join(", "),
            paths.config_file.display()
        );
    }

    let resolved = load_resolved(paths)?;
    let configured: Vec<String> = resolved.languages.iter().map(|l| l.code.clone()).collect();
    let missing_models: Vec<&str> = resolved
        .languages
        .iter()
        .filter(|l| !models::model_installed(paths, l.model))
        .map(|l| l.code.as_str())
        .collect();
    if !missing_models.is_empty() {
        println!(
            "warning: models missing for configured languages: {} (run `tinytype models install`)",
            missing_models.join(", ")
        );
    }

    let target = added
        .first()
        .or_else(|| {
            if explicit {
                installed_codes.first()
            } else {
                None
            }
        })
        .cloned();
    let switch_hint = match &target {
        Some(code) => {
            format!("press the language shortcut or run `tinytype language {code}` to switch")
        }
        None => "press the language shortcut to switch languages".to_string(),
    };

    if !explicit && added.is_empty() {
        // No explicit opt-in: only touch the daemon if its config is stale.
        let Some(status) = ipc::send_request("status", &paths.socket_file).ok() else {
            return Ok(());
        };
        if daemon_languages(&status).as_deref() == Some(configured.as_slice()) {
            return Ok(());
        }
    }

    let Some(status) = ipc::send_request("status", &paths.socket_file).ok() else {
        if service::is_installed() {
            println!(
                "Start the service so the new language is picked up: {}",
                service::restart_command()
            );
        } else {
            println!(
                "Start the daemon (`tinytype daemon` or `tinytype service install`), then {switch_hint}."
            );
        }
        return Ok(());
    };

    if daemon_languages(&status).as_deref() == Some(configured.as_slice()) {
        if !added.is_empty() {
            println!(
                "config updated; the running daemon already has languages: {}",
                configured.join(", ")
            );
        }
        println!("Switch with the language shortcut.");
        if let Some(code) = &target {
            println!("Or run `tinytype language {code}`.");
        }
        return Ok(());
    }

    if service::is_installed() {
        println!("restarting the service to apply the new language list…");
        match service::restart().and_then(|()| {
            wait_for_daemon_languages(&paths.socket_file, &configured, Duration::from_secs(8))
        }) {
            Ok(()) => println!(
                "service restarted with languages: {} — {switch_hint}.",
                configured.join(", ")
            ),
            Err(e) => {
                println!("warning: could not verify the restarted service: {e:#}");
                println!("restart it manually with: {}", service::restart_command());
            }
        }
    } else {
        println!("config updated, but the foreground daemon still has the old language list.");
        println!(
            "Restart it (`tinytype quit`, then run `tinytype daemon` again), then {switch_hint}."
        );
    }
    Ok(())
}

/// Parse the `languages: en, hi` line from `tinytype status` output.
fn daemon_languages(status: &str) -> Option<Vec<String>> {
    status.lines().find_map(|line| {
        line.trim().strip_prefix("languages:").map(|rest| {
            rest.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
    })
}

fn wait_for_daemon_languages(socket: &Path, expected: &[String], timeout: Duration) -> Result<()> {
    let start = Instant::now();
    loop {
        if let Ok(status) = ipc::send_request("status", socket) {
            if daemon_languages(&status).as_deref() == Some(expected) {
                return Ok(());
            }
        }
        if start.elapsed() >= timeout {
            bail!(
                "timed out waiting for the daemon to restart with languages: {}",
                expected.join(", ")
            );
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// Whether the running daemon reports working Accessibility permission.
fn daemon_paste_ok(status: &str) -> Option<bool> {
    status.lines().find_map(|line| {
        line.trim()
            .strip_prefix("paste:")
            .map(|value| value.trim().eq_ignore_ascii_case("ok"))
    })
}

fn cmd_config(paths: &Paths, command: ConfigCommand) -> Result<()> {
    match command {
        ConfigCommand::Path => {
            println!("{}", paths.config_file.display());
            Ok(())
        }
        ConfigCommand::Show => {
            let _ = config::load_or_create(&paths.config_file)?;
            let text = fs::read_to_string(&paths.config_file)
                .with_context(|| format!("read {}", paths.config_file.display()))?;
            print!("{text}");
            Ok(())
        }
        ConfigCommand::Init { force } => {
            if paths.config_file.exists() && !force {
                bail!(
                    "config already exists: {} (use `config init --force` to overwrite)",
                    paths.config_file.display()
                );
            }
            if let Some(parent) = paths.config_file.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            fs::write(&paths.config_file, Config::default().to_toml())
                .with_context(|| format!("write {}", paths.config_file.display()))?;
            println!("wrote {}", paths.config_file.display());
            Ok(())
        }
    }
}

fn cmd_doctor(paths: &Paths, open: bool) -> Result<()> {
    let mut ok = true;
    println!("tinytype doctor");
    println!("  config: {}", paths.config_file.display());
    println!("  data:   {}", paths.data_dir.display());
    println!("  models: {}", paths.models_dir.display());

    let cfg = match config::load_or_create(&paths.config_file) {
        Ok(c) => c,
        Err(e) => {
            println!("[!!] config: {e:#}");
            return Err(e);
        }
    };
    let resolved = match cfg.resolve() {
        Ok(r) => r,
        Err(e) => {
            println!("[!!] config: {e:#}");
            return Err(e);
        }
    };

    println!();
    println!("Config");
    println!(
        "  languages: {}",
        resolved
            .languages
            .iter()
            .map(|l| l.code.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "  starting language: {}",
        catalog::language_display(&resolved.language.code)
    );
    println!(
        "  toggle: {} ({})",
        resolved.toggle.spec,
        hotkeys::pretty(&resolved.toggle.spec)
    );
    match &resolved.cycle {
        Some(c) => println!(
            "  language shortcut: {} ({})",
            c.spec,
            hotkeys::pretty(&c.spec)
        ),
        None => println!("  language shortcut: disabled"),
    }
    println!(
        "  beam: {}, threads: {}",
        resolved.beam,
        models::effective_threads(resolved.threads)
    );

    println!();
    println!("Models");
    let mut seen = std::collections::HashSet::new();
    for lang in &resolved.languages {
        if !seen.insert(lang.model.file) {
            continue;
        }
        match models::installed_size(paths, lang.model.file) {
            Some(size) => println!(
                "[ok] {} ({:.1} MB) — {}",
                lang.model.file,
                size as f64 / 1e6,
                lang.model.name
            ),
            None => {
                ok = false;
                println!(
                    "[!!] {} is not installed — run: tinytype models install {}",
                    lang.model.file, lang.code
                );
            }
        }
    }
    match models::installed_size(paths, models::VAD_FILE) {
        Some(size) => println!("[ok] {} ({:.1} MB)", models::VAD_FILE, size as f64 / 1e6),
        None => {
            ok = false;
            println!(
                "[!!] {} is not installed — run: tinytype models install",
                models::VAD_FILE
            );
        }
    }

    if ok {
        let threads = models::effective_threads(resolved.threads);
        for (file, result) in models::probe_models(paths, &resolved.languages, threads) {
            match result {
                Ok(()) => println!("[ok] loaded {file} with {threads} thread(s)"),
                Err(e) => {
                    ok = false;
                    println!("[!!] could not load {file}: {e:#}");
                }
            }
        }
    }

    let daemon_status = ipc::send_request("status", &paths.socket_file).ok();
    let daemon_paste = daemon_status.as_deref().and_then(daemon_paste_ok);

    println!();
    println!("Microphone & permissions");
    match audio::input_device_name() {
        Ok(name) => println!("[ok] input device: {name}"),
        Err(e) => {
            ok = false;
            println!("[!!] input device: {e:#}");
            println!(
                "     On macOS allow microphone access in System Settings → Privacy & Security → Microphone."
            );
            if open {
                platform::open_microphone_settings();
            }
        }
    }
    let process_trusted = platform::accessibility_trusted();
    if process_trusted {
        println!("[ok] Accessibility for this process (the terminal or app running doctor)");
    } else if daemon_status.is_some() {
        println!(
            "[--] Accessibility for this process is not granted (the running daemon's permission is checked below)"
        );
    } else {
        ok = false;
        println!("[!!] Accessibility for this process is missing");
        for line in platform::permission_help().lines() {
            println!("     {line}");
        }
        if open {
            platform::open_accessibility_settings();
        }
    }

    println!();
    println!("Daemon");
    match &daemon_status {
        Some(status) => {
            for line in status.lines() {
                println!("  {line}");
            }
            match daemon_paste {
                Some(true) => {}
                Some(false) => {
                    ok = false;
                    println!();
                    println!(
                        "[!!] The running daemon cannot paste yet: its own Accessibility permission is missing."
                    );
                    if service::is_installed() {
                        println!(
                            "     macOS may still show tinytype enabled from an older install. Remove the tinytype"
                        );
                        println!(
                            "     entry with − and re-add it, or reset it and restart the service for a fresh prompt:"
                        );
                        #[cfg(target_os = "macos")]
                        println!("       tccutil reset Accessibility dhokla.tinytype.app");
                        println!("       {}", service::restart_command());
                        println!(
                            "     Then enable tinytype in System Settings → Privacy & Security → Accessibility."
                        );
                    } else {
                        println!(
                            "     Grant Accessibility to the app that started the daemon (see above)."
                        );
                    }
                    if open {
                        platform::open_accessibility_settings();
                    }
                }
                None => {
                    ok = false;
                    println!(
                        "[!!] could not read the running daemon's paste permission; check `tinytype status`"
                    );
                }
            }
        }
        None => println!(
            "  not running (start with `tinytype daemon`, or install the service with `tinytype service install`)"
        ),
    }

    println!();
    if ok {
        println!("Everything tinytype needs is ready.");
        Ok(())
    } else {
        bail!("doctor found issues to fix (see [!!] above)")
    }
}

fn cmd_transcribe(
    paths: &Paths,
    file: &Path,
    lang_override: Option<&str>,
    beam_override: Option<usize>,
) -> Result<()> {
    let resolved = load_resolved(paths)?;
    let lang = match lang_override {
        // Any supported language is fine for offline testing, even one not in config.
        Some(raw) => catalog::resolve_lang(raw)?,
        None => resolved.language.clone(),
    };
    if !models::model_installed(paths, lang.model) {
        bail!(
            "model for `{}` is not installed ({})\nrun: tinytype models install {}",
            lang.code,
            lang.model.file,
            lang.code
        );
    }
    let beam = beam_override.unwrap_or(resolved.beam);
    if beam == 0 || beam > 8 {
        bail!("--beam must be between 1 and 8");
    }

    let (pcm, orig_rate, orig_channels) = models::read_wav_16k(file)?;
    eprintln!(
        "tinytype: WAV {} Hz, {} ch -> {:.2}s at 16 kHz mono",
        orig_rate,
        orig_channels,
        pcm.len() as f32 / tinyasr::SAMPLE_RATE as f32
    );

    let threads = models::effective_threads(resolved.threads);
    let started = Instant::now();
    let loaded = models::LoadedModel::load(paths, &lang, threads)?;
    let load_secs = started.elapsed().as_secs_f32();
    let started = Instant::now();
    let text = loaded.transcribe(&lang.code, beam, &pcm)?;
    let decode_secs = started.elapsed().as_secs_f32();
    eprintln!(
        "tinytype: {} [{}], beam {}, {} thread(s): load {:.2}s, transcribe {:.2}s",
        catalog::language_display(&lang.code),
        lang.model.file,
        beam,
        loaded.threads,
        load_secs,
        decode_secs
    );
    if text.is_empty() {
        eprintln!("tinytype: (no speech detected)");
    } else {
        println!("{text}");
    }
    Ok(())
}

fn cmd_service(paths: &Paths, command: ServiceCommand) -> Result<()> {
    match command {
        ServiceCommand::Install => {
            let resolved = load_resolved(paths)?;
            let missing: Vec<&ResolvedLang> = resolved
                .languages
                .iter()
                .filter(|l| !models::model_installed(paths, l.model))
                .collect();
            if !missing.is_empty() {
                bail!(
                    "models for these configured languages are not installed: {}\nrun: tinytype models install",
                    missing
                        .iter()
                        .map(|l| l.code.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            service::install(paths)?;
            println!("  logs: {}", service::logs_hint(paths));
            Ok(())
        }
        ServiceCommand::Uninstall => service::uninstall(paths),
        ServiceCommand::Status => service::status(paths),
    }
}

#[cfg(test)]
mod tests {
    use super::{daemon_languages, daemon_paste_ok};

    #[test]
    fn parses_daemon_paste_state() {
        assert_eq!(daemon_paste_ok("state: idle\npaste: ok\n"), Some(true));
        assert_eq!(
            daemon_paste_ok("paste: MISSING (pasting will copy to clipboard only)\n"),
            Some(false)
        );
        assert_eq!(daemon_paste_ok("state: idle\n"), None);
    }

    #[test]
    fn parses_daemon_languages() {
        assert_eq!(
            daemon_languages("state: idle\nlanguages: en, hi\n"),
            Some(vec!["en".to_string(), "hi".to_string()])
        );
        assert_eq!(daemon_languages("state: idle\n"), None);
    }
}
