//! Optional start-at-login integration. macOS LaunchAgent and Linux systemd
//! user unit are implemented; Windows prints manual Task Scheduler guidance.

#[cfg(not(windows))]
use std::process::Command;

#[cfg(not(windows))]
use anyhow::Context;
use anyhow::{Result, bail};

use crate::paths::Paths;

#[cfg(target_os = "macos")]
const MAC_LABEL: &str = "dhokla.tinytype.daemon";
#[cfg(target_os = "macos")]
const LEGACY_MAC_LABEL: &str = "dev.tinytype.daemon";
#[cfg(target_os = "macos")]
const MAC_BUNDLE_ID: &str = "dhokla.tinytype.app";
#[cfg(target_os = "macos")]
const MAC_APP_NAME: &str = "tinytype.app";
#[cfg(target_os = "macos")]
const APP_ICON: &[u8] = include_bytes!("../assets/AppIcon.icns");
#[cfg(all(unix, not(target_os = "macos")))]
const LINUX_UNIT: &str = "tinytype.service";

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    fn uid() -> u32 {
        unsafe { libc::getuid() }
    }

    fn home() -> Result<PathBuf> {
        Ok(PathBuf::from(
            std::env::var_os("HOME").context("HOME is not set")?,
        ))
    }

    fn plist_path() -> Result<PathBuf> {
        Ok(home()?
            .join("Library/LaunchAgents")
            .join(format!("{MAC_LABEL}.plist")))
    }

    fn legacy_plist_path() -> Result<PathBuf> {
        Ok(home()?
            .join("Library/LaunchAgents")
            .join(format!("{LEGACY_MAC_LABEL}.plist")))
    }

    fn app_bundle_path() -> Result<PathBuf> {
        Ok(home()?.join("Applications").join(MAC_APP_NAME))
    }

    fn info_plist() -> String {
        let version = env!("CARGO_PKG_VERSION");
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>tinytype</string>
    <key>CFBundleExecutable</key>
    <string>tinytype</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>{MAC_BUNDLE_ID}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>tinytype</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>{version}</string>
    <key>CFBundleVersion</key>
    <string>{version}</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>tinytype uses the microphone to record speech for local, on-device transcription.</string>
</dict>
</plist>
"#
        )
    }

    /// Build a minimal `tinytype.app` in a staging directory, ad-hoc sign it,
    /// and return the staging path. The caller swaps it into place after
    /// stopping any previous agent.
    fn stage_app_bundle(apps_dir: &Path) -> Result<PathBuf> {
        let exe = std::env::current_exe().context("locate current tinytype executable")?;
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        let staging = apps_dir.join(format!(".{MAC_APP_NAME}.staging"));
        if staging.exists() {
            fs::remove_dir_all(&staging)
                .with_context(|| format!("remove stale {}", staging.display()))?;
        }
        let contents = staging.join("Contents");
        let macos = contents.join("MacOS");
        let resources = contents.join("Resources");
        fs::create_dir_all(&macos).with_context(|| format!("create {}", macos.display()))?;
        fs::create_dir_all(&resources)
            .with_context(|| format!("create {}", resources.display()))?;

        let bundle_exe = macos.join("tinytype");
        fs::copy(&exe, &bundle_exe)
            .with_context(|| format!("copy {} into the app bundle", exe.display()))?;
        fs::set_permissions(&bundle_exe, fs::Permissions::from_mode(0o755))?;
        fs::write(contents.join("Info.plist"), info_plist())
            .with_context(|| format!("write {}", contents.join("Info.plist").display()))?;
        fs::write(resources.join("AppIcon.icns"), APP_ICON)
            .with_context(|| format!("write {}", resources.join("AppIcon.icns").display()))?;

        // Ad-hoc sign the bundle so macOS has a stable bundle identity for TCC
        // (Accessibility / Microphone) and the icon/Info.plist are honoured.
        let out = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&staging)
            .output()
            .context("run codesign for tinytype.app")?;
        if !out.status.success() {
            let _ = fs::remove_dir_all(&staging);
            bail!(
                "codesign failed for tinytype.app: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(staging)
    }

    fn bootout(plist: &Path) {
        let domain = format!("gui/{}", uid());
        let _ = Command::new("launchctl")
            .args(["bootout", &domain])
            .arg(plist)
            .output();
    }

    fn program_args(config: &Path, app: &Path) -> Vec<String> {
        let config = fs::canonicalize(config).unwrap_or_else(|_| config.to_path_buf());
        vec![
            app.join("Contents/MacOS/tinytype")
                .to_string_lossy()
                .into_owned(),
            "--config".into(),
            config.to_string_lossy().into_owned(),
            "daemon".into(),
        ]
    }

    pub fn install(paths: &Paths) -> Result<()> {
        let plist = plist_path()?;
        let legacy = legacy_plist_path()?;
        let apps_dir = home()?.join("Applications");
        fs::create_dir_all(&apps_dir).with_context(|| format!("create {}", apps_dir.display()))?;
        let app = app_bundle_path()?;

        // Build and sign the new bundle first, so a failure leaves any running
        // service untouched.
        let staging = stage_app_bundle(&apps_dir)?;

        // Stop an existing agent (including the legacy label) before swapping.
        bootout(&plist);
        let had_legacy = legacy.exists();
        if had_legacy {
            bootout(&legacy);
            let _ = fs::remove_file(&legacy);
        }

        // Refuse to continue if some other daemon (e.g. one started from a
        // terminal) is still using the control socket.
        if crate::ipc::send_request("status", &paths.socket_file).is_ok() {
            let _ = fs::remove_dir_all(&staging);
            bail!(
                "another tinytype daemon is already running; stop it with `tinytype quit` and run `tinytype service install` again"
            );
        }

        if app.exists() {
            fs::remove_dir_all(&app).with_context(|| format!("remove {}", app.display()))?;
        }
        fs::rename(&staging, &app).with_context(|| format!("install {}", app.display()))?;

        if let Some(parent) = plist.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        fs::create_dir_all(&paths.data_dir)
            .with_context(|| format!("create {}", paths.data_dir.display()))?;
        let log_path = paths.data_dir.join("tinytype.log");
        let args = program_args(&paths.config_file, &app);
        let args_xml = args
            .iter()
            .map(|a| format!("        <string>{}</string>", xml_escape(a)))
            .collect::<Vec<_>>()
            .join("\n");
        let plist_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{MAC_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
{args_xml}
    </array>
    <key>EnvironmentVariables</key>
    <dict>
        <key>TINYTYPE_SERVICE</key>
        <string>1</string>
    </dict>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <dict>
        <key>SuccessfulExit</key>
        <false/>
    </dict>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#,
            log = xml_escape(&log_path.to_string_lossy())
        );
        fs::write(&plist, plist_xml).with_context(|| format!("write {}", plist.display()))?;
        let _ = fs::set_permissions(&plist, fs::Permissions::from_mode(0o644));

        let domain = format!("gui/{}", uid());
        let output = Command::new("launchctl")
            .args(["bootstrap", &domain])
            .arg(&plist)
            .output()
            .context("run launchctl bootstrap")?;
        if !output.status.success() {
            bail!(
                "launchctl bootstrap failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        println!("installed and started LaunchAgent {MAC_LABEL}");
        println!("  app:   {}", app.display());
        println!("  plist: {}", plist.display());
        println!("  log:   {}", log_path.display());
        println!();
        println!("macOS attributes permissions to tinytype.app, not your terminal.");
        println!("The daemon shows a permission prompt for Accessibility; enable tinytype in");
        println!(
            "System Settings → Privacy & Security → Accessibility (open it with `tinytype doctor --open`)."
        );
        println!("The first recording prompts for Microphone access.");
        Ok(())
    }

    pub fn uninstall(_paths: &Paths) -> Result<()> {
        let plist = plist_path()?;
        let legacy = legacy_plist_path()?;
        bootout(&plist);
        if legacy.exists() {
            bootout(&legacy);
            fs::remove_file(&legacy).with_context(|| format!("remove {}", legacy.display()))?;
        }
        if plist.exists() {
            fs::remove_file(&plist).with_context(|| format!("remove {}", plist.display()))?;
        }
        let app = app_bundle_path()?;
        if app.exists() {
            fs::remove_dir_all(&app).with_context(|| format!("remove {}", app.display()))?;
            println!("removed {}", app.display());
        }
        println!("uninstalled LaunchAgent {MAC_LABEL}");
        Ok(())
    }

    pub fn status(_paths: &Paths) -> Result<()> {
        let plist = plist_path()?;
        let legacy = legacy_plist_path()?;
        let app = app_bundle_path()?;
        let target = format!("gui/{}/{MAC_LABEL}", uid());
        let output = Command::new("launchctl")
            .args(["print", &target])
            .output()
            .context("run launchctl print")?;
        if output.status.success() {
            println!("LaunchAgent loaded: {}", plist.display());
            println!("  app: {}", app.display());
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with("state =")
                    || t.starts_with("pid =")
                    || t.starts_with("last exit code =")
                {
                    println!("  {t}");
                }
            }
        } else if plist.exists() {
            println!(
                "LaunchAgent plist exists but is not loaded: {}",
                plist.display()
            );
        } else if legacy.exists() {
            println!(
                "legacy LaunchAgent {LEGACY_MAC_LABEL} is installed; run `tinytype service install` to migrate"
            );
        } else {
            println!("LaunchAgent not installed");
        }
        Ok(())
    }

    pub fn logs_hint(paths: &Paths) -> String {
        format!("tail -f {}", paths.data_dir.join("tinytype.log").display())
    }

    pub fn is_installed() -> bool {
        plist_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn restart_command() -> String {
        format!("launchctl kickstart -k gui/{}/{MAC_LABEL}", uid())
    }

    pub fn restart() -> Result<()> {
        let output = Command::new("launchctl")
            .args(["kickstart", "-k", &format!("gui/{}/{MAC_LABEL}", uid())])
            .output()
            .context("run launchctl kickstart")?;
        if !output.status.success() {
            bail!(
                "launchctl kickstart failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn unit_path() -> Result<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .context("neither XDG_CONFIG_HOME nor HOME is set")?;
        Ok(base.join("systemd/user").join(LINUX_UNIT))
    }

    fn program_args(paths: &Paths) -> Result<Vec<String>> {
        let exe = std::env::current_exe().context("locate current tinytype executable")?;
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        let config =
            fs::canonicalize(&paths.config_file).unwrap_or_else(|_| paths.config_file.clone());
        let args = vec![
            exe.to_string_lossy().into_owned(),
            "--config".into(),
            config.to_string_lossy().into_owned(),
            "daemon".into(),
        ];
        Ok(args)
    }

    pub fn install(paths: &Paths) -> Result<()> {
        let unit = unit_path()?;
        if let Some(parent) = unit.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        let args = program_args(paths)?
            .iter()
            .map(|a| format!("\"{}\"", a.replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(" ");
        let text = format!(
            "[Unit]\nDescription=tinytype local dictation daemon\nAfter=graphical-session.target\n\n[Service]\nType=simple\nExecStart={args}\nRestart=on-failure\nRestartSec=2\n\n[Install]\nWantedBy=default.target\n"
        );
        fs::write(&unit, text).with_context(|| format!("write {}", unit.display()))?;
        let run = |args: &[&str]| -> Result<()> {
            let out = Command::new("systemctl")
                .args(args)
                .output()
                .context("run systemctl --user")?;
            if !out.status.success() {
                bail!(
                    "systemctl --user {} failed: {}",
                    args.join(" "),
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            Ok(())
        };
        run(&["--user", "daemon-reload"])?;
        run(&["--user", "enable", "--now", LINUX_UNIT])?;
        println!("installed and started systemd user unit {}", unit.display());
        println!(
            "If the service cannot reach X11, run `tinytype toggle` from a desktop custom shortcut instead (Wayland workaround)."
        );
        Ok(())
    }

    pub fn uninstall(_paths: &Paths) -> Result<()> {
        let unit = unit_path()?;
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "--now", LINUX_UNIT])
            .output();
        if unit.exists() {
            fs::remove_file(&unit).with_context(|| format!("remove {}", unit.display()))?;
        }
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
        println!("uninstalled systemd user unit {LINUX_UNIT}");
        Ok(())
    }

    pub fn status(_paths: &Paths) -> Result<()> {
        let unit = unit_path()?;
        if unit.exists() {
            println!("systemd unit file: {}", unit.display());
        } else {
            println!("systemd unit not installed");
            return Ok(());
        }
        let out = Command::new("systemctl")
            .args(["--user", "is-active", LINUX_UNIT])
            .output();
        match out {
            Ok(o) => println!(
                "systemd state: {}",
                String::from_utf8_lossy(&o.stdout).trim()
            ),
            Err(e) => println!("could not run systemctl: {e}"),
        }
        Ok(())
    }

    pub fn logs_hint(_paths: &Paths) -> String {
        "journalctl --user -u tinytype.service -f".into()
    }

    pub fn is_installed() -> bool {
        unit_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn restart_command() -> String {
        format!("systemctl --user restart {LINUX_UNIT}")
    }

    pub fn restart() -> Result<()> {
        let out = Command::new("systemctl")
            .args(["--user", "restart", LINUX_UNIT])
            .output()
            .context("run systemctl --user restart")?;
        if !out.status.success() {
            bail!(
                "systemctl --user restart failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;

    pub fn install(_paths: &Paths) -> Result<()> {
        bail!(
            "start-at-login install is not implemented on Windows yet.\n\
             Create a Task Scheduler task at logon with action: \"<path-to>\\tinytype.exe\" daemon"
        )
    }
    pub fn uninstall(_paths: &Paths) -> Result<()> {
        bail!(
            "start-at-login uninstall is not implemented on Windows yet; remove the Task Scheduler task manually"
        )
    }
    pub fn status(_paths: &Paths) -> Result<()> {
        println!("Windows start-at-login status is not implemented; check Task Scheduler manually");
        Ok(())
    }
    pub fn logs_hint(_paths: &Paths) -> String {
        "run `tinytype daemon` in a terminal to see logs".into()
    }

    pub fn is_installed() -> bool {
        false
    }

    pub fn restart_command() -> String {
        "start the tinytype daemon again".into()
    }

    pub fn restart() -> Result<()> {
        bail!("restarting the service is not implemented on Windows yet")
    }
}

pub use imp::{install, is_installed, logs_hint, restart, restart_command, status, uninstall};
