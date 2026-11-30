use crate::config::{Config, CONFIG_FILE_NAME};
use crate::util;
use std::path::Path;

pub const LAUNCHER_EXE: &str = "usb-launcher.exe";

#[derive(Clone, Copy, Debug)]
pub struct DeployOptions {
    pub copy_payload: bool,
    pub write_start_cmd: bool,
    pub write_autorun: bool,
    pub write_autoplay: bool,
}

impl Default for DeployOptions {
    fn default() -> Self {
        Self {
            copy_payload: true,
            write_start_cmd: true,
            write_autorun: false,
            write_autoplay: true,
        }
    }
}

/// Schreibt Launcher, Konfiguration und Beidateien auf `root` (Stick-Wurzel).
/// Liefert die angepasste Konfiguration zurueck (Pfade relativ zum Stick).
pub fn deploy(
    root: &Path,
    cfg: &Config,
    base_dir: &Path,
    exe_src: &Path,
    opts: &DeployOptions,
) -> Result<Config, String> {
    if !root.is_dir() {
        return Err(format!("Zielordner {} ist nicht erreichbar.", root.display()));
    }

    let mut cfg = cfg.clone();
    let mut payload = cfg.payload.clone();

    if payload.kind.is_command() {
        if payload.target.trim().is_empty() {
            return Err("Bitte einen Befehl eingeben.".to_string());
        }
    } else {
        if payload.target.trim().is_empty() {
            return Err("Bitte eine Datei auswaehlen.".to_string());
        }
        let src = payload.resolved_target(base_dir);
        if !src.is_file() {
            return Err(format!("Datei nicht gefunden: {}", src.display()));
        }

        let inside = util::strip_root(root, &src);
        if opts.copy_payload && inside.is_none() {
            let dir = root.join("payload");
            std::fs::create_dir_all(&dir).map_err(|e| {
                format!("Ordner {} konnte nicht erstellt werden: {e}", dir.display())
            })?;
            let name = src
                .file_name()
                .map(|n| n.to_os_string())
                .ok_or_else(|| "Ungueltiger Dateiname.".to_string())?;
            let dst = dir.join(&name);
            std::fs::copy(&src, &dst)
                .map_err(|e| format!("Kopieren nach {} fehlgeschlagen: {e}", dst.display()))?;
            payload.target = format!("payload\\{}", name.to_string_lossy());
        } else if let Some(rel) = inside {
            payload.target = rel.to_string_lossy().to_string();
        } else {
            payload.target = src.to_string_lossy().to_string();
        }
    }

    if !payload.cwd.trim().is_empty() {
        if let Some(c) = payload.resolved_cwd(base_dir) {
            if let Some(rel) = util::strip_root(root, &c) {
                payload.cwd = rel.to_string_lossy().to_string();
            }
        }
    }

    cfg.payload = payload;

    // 1. Launcher auf den Stick legen (ausser er laeuft schon von dort).
    let exe_dst = root.join(LAUNCHER_EXE);
    let same_file =
        exe_src.to_string_lossy().to_lowercase() == exe_dst.to_string_lossy().to_lowercase();
    if !same_file {
        std::fs::copy(exe_src, &exe_dst)
            .map_err(|e| format!("Kopieren nach {} fehlgeschlagen: {e}", exe_dst.display()))?;
    }

    // 2. Konfiguration.
    cfg.save(&root.join(CONFIG_FILE_NAME))?;

    // 3. Optionale Beidateien.
    if opts.write_start_cmd {
        util::write_text(&root.join("Start.cmd"), START_CMD)?;
    }
    if opts.write_autorun {
        util::write_text(&root.join("autorun.inf"), AUTORUN_INF)?;
    }
    if opts.write_autoplay {
        util::write_text(&root.join("setup-autoplay.ps1"), AUTOPLAY_PS1)?;
    }

    Ok(cfg)
}

pub const START_CMD: &str = r#"@echo off
rem Startet die auf diesem Stick konfigurierte Aktion.
cd /d "%~dp0"
"%~dp0usb-launcher.exe" run
"#;

pub const AUTORUN_INF: &str = r#"[autorun]
open=usb-launcher.exe run
action=USB Launcher starten
icon=usb-launcher.exe,0
label=USB Launcher
shell\open=Starten
shell\open\command=usb-launcher.exe run
"#;

pub const AUTOPLAY_PS1: &str = r#"# Registriert den USB Launcher als AutoPlay-Aktion fuer den aktuellen Benutzer.
# Einmal ausfuehren (kein Administrator noetig). Windows zeigt beim Einstecken
# einen Hinweis; einmal "Immer diese Aktion ausfuehren" waehlen.

$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'usb-launcher.exe'
if (-not (Test-Path $exe)) { throw "usb-launcher.exe nicht gefunden neben diesem Skript." }

$handler = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers\Handlers\UsbLauncherRun'
New-Item -Path $handler -Force | Out-Null
Set-ItemProperty -Path $handler -Name 'Action'      -Value 'USB Launcher starten'
Set-ItemProperty -Path $handler -Name 'Provider'    -Value 'USB Launcher'
Set-ItemProperty -Path $handler -Name 'InvokeProgID' -Value 'UsbLauncher.AutoPlay'
Set-ItemProperty -Path $handler -Name 'InvokeVerb'  -Value 'open'
Set-ItemProperty -Path $handler -Name 'DefaultIcon' -Value "$exe,0"

$cls = 'HKCU:\Software\Classes\UsbLauncher.AutoPlay\shell\open\command'
New-Item -Path $cls -Force | Out-Null
Set-ItemProperty -Path $cls -Name '(default)' -Value "`"$exe`" run"

foreach ($event in @('StorageOnArrival', 'MixedContentOnArrival')) {
    $key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers\EventHandlers\$event"
    New-Item -Path $key -Force | Out-Null
    New-ItemProperty -Path $key -Name 'UsbLauncherRun' -Value '' -PropertyType String -Force | Out-Null
}

Write-Host "AutoPlay-Eintrag registriert. Stick abziehen und wieder einstecken."
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PayloadKind;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("usb-launcher-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn copies_payload_and_writes_relative_config() {
        let tmp = temp_dir("deploy");
        let usb = tmp.join("usb");
        let src_dir = tmp.join("src");
        std::fs::create_dir_all(&usb).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("tool.bat"), "@echo off").unwrap();

        let exe = tmp.join("launcher.exe");
        std::fs::write(&exe, b"fake").unwrap();

        let mut cfg = Config::default();
        cfg.payload.kind = PayloadKind::Bat;
        cfg.payload.target = src_dir.join("tool.bat").to_string_lossy().to_string();

        let out = deploy(&usb, &cfg, &src_dir, &exe, &DeployOptions::default()).unwrap();

        assert_eq!(out.payload.target, "payload\\tool.bat");
        assert!(usb.join("payload").join("tool.bat").is_file());
        assert!(usb.join(LAUNCHER_EXE).is_file());
        assert!(usb.join("Start.cmd").is_file());
        assert!(usb.join("setup-autoplay.ps1").is_file());
        assert!(!usb.join("autorun.inf").exists());

        let loaded = Config::load(&usb.join(CONFIG_FILE_NAME));
        assert_eq!(loaded.payload.target, "payload\\tool.bat");
        assert_eq!(loaded.payload.kind, PayloadKind::Bat);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn keeps_files_already_on_the_stick() {
        let tmp = temp_dir("deploy-inside");
        let usb = tmp.join("usb");
        std::fs::create_dir_all(usb.join("tools")).unwrap();
        std::fs::write(usb.join("tools").join("x.exe"), b"x").unwrap();

        let exe = tmp.join("launcher.exe");
        std::fs::write(&exe, b"fake").unwrap();

        let mut cfg = Config::default();
        cfg.payload.kind = PayloadKind::Exe;
        cfg.payload.target = usb.join("tools").join("x.exe").to_string_lossy().to_string();

        let out = deploy(&usb, &cfg, &tmp, &exe, &DeployOptions::default()).unwrap();

        assert_eq!(out.payload.target, "tools\\x.exe");
        assert!(!usb.join("payload").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_missing_payload() {
        let tmp = temp_dir("deploy-missing");
        let usb = tmp.join("usb");
        std::fs::create_dir_all(&usb).unwrap();
        let exe = tmp.join("launcher.exe");
        std::fs::write(&exe, b"fake").unwrap();

        let mut cfg = Config::default();
        cfg.payload.target = tmp.join("gibtsnicht.exe").to_string_lossy().to_string();

        let err = deploy(&usb, &cfg, &tmp, &exe, &DeployOptions::default()).unwrap_err();
        assert!(err.contains("nicht gefunden"), "{err}");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
