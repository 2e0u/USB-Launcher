use crate::config::{Payload, PayloadKind};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use std::os::windows::process::CommandExt;

use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Logger {
    path: Option<PathBuf>,
}

impl Logger {
    pub fn new(base: &Path) -> Self {
        Self {
            path: Some(base.join("usb-launcher.log")),
        }
    }

    pub fn log(&self, msg: &str) {
        let line = format!("[{}] {}\r\n", crate::util::timestamp(), msg);
        if let Some(p) = &self.path {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
                let _ = f.write_all(line.as_bytes());
            }
        }
        let _ = write!(std::io::stdout(), "{line}");
    }
}

/// Fuehrt die konfigurierte Aktion aus. Gibt eine Kurzbeschreibung zurueck.
pub fn run_payload(payload: &Payload, base: &Path, logger: &Logger) -> Result<String, String> {
    if payload.delay_ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(
            payload.delay_ms.min(600_000),
        ));
    }

    let args = split_args(&payload.args);
    let cwd = payload.resolved_cwd(base);

    if matches!(payload.kind, PayloadKind::Bat | PayloadKind::Cmd) && crate::util::cmd_disabled() {
        return Err(
            "Die Eingabeaufforderung (cmd.exe) ist auf diesem PC per Richtlinie deaktiviert \
             (DisableCMD). Batch- und CMD-Aktionen koennen hier nicht ausgefuehrt werden."
                .to_string(),
        );
    }

    if payload.elevated {
        return run_elevated(payload, base, &args, cwd.as_deref(), logger);
    }

    let (mut cmd, desc) = match payload.kind {
        PayloadKind::Cmd => {
            let raw = crate::util::expand_usb(payload.target.trim(), base);
            if raw.is_empty() {
                return Err("Es ist kein Befehl hinterlegt.".to_string());
            }
            let mut c = Command::new("cmd.exe");
            c.raw_arg("/C");
            c.raw_arg(&raw);
            (c, format!("cmd.exe /C {raw}"))
        }
        PayloadKind::Bat => {
            let target = require_file(payload, base)?;
            let line = cmd_line(&target, &args);
            let mut c = Command::new("cmd.exe");
            c.raw_arg("/C");
            c.raw_arg(&line);
            (c, format!("cmd.exe /C {line}"))
        }
        PayloadKind::PowerShell => {
            let target = require_file(payload, base)?;
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&target)
                .args(&args);
            let desc = format!(
                "powershell.exe -File \"{}\" {}",
                target.display(),
                join_quoted(&args)
            );
            (c, desc)
        }
        PayloadKind::Exe => {
            let target = require_file(payload, base)?;
            let mut c = Command::new(&target);
            c.args(&args);
            let desc = format!("\"{}\" {}", target.display(), join_quoted(&args));
            (c, desc)
        }
    };

    if let Some(dir) = &cwd {
        if dir.is_dir() {
            cmd.current_dir(dir);
        }
    }
    if payload.hidden {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    logger.log(&format!("Starte: {desc}"));
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Start von {desc} fehlgeschlagen: {e}"))?;

    if payload.wait {
        match child.wait() {
            Ok(status) => logger.log(&format!(
                "Beendet. Exit-Code: {}",
                status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "unbekannt".to_string())
            )),
            Err(e) => logger.log(&format!("Warten auf Prozess fehlgeschlagen: {e}")),
        }
    }

    Ok(desc)
}

fn run_elevated(
    payload: &Payload,
    base: &Path,
    args: &[String],
    cwd: Option<&Path>,
    logger: &Logger,
) -> Result<String, String> {
    let (file, params) = match payload.kind {
        PayloadKind::Exe => {
            let target = require_file(payload, base)?;
            (
                target.to_string_lossy().to_string(),
                join_quoted(args),
            )
        }
        PayloadKind::Bat => {
            let target = require_file(payload, base)?;
            (
                "cmd.exe".to_string(),
                format!("/C {}", cmd_line(&target, args)),
            )
        }
        PayloadKind::PowerShell => {
            let target = require_file(payload, base)?;
            (
                "powershell.exe".to_string(),
                format!(
                    "-NoProfile -ExecutionPolicy Bypass -File \"{}\" {}",
                    target.display(),
                    join_quoted(args)
                ),
            )
        }
        PayloadKind::Cmd => {
            let raw = crate::util::expand_usb(payload.target.trim(), base);
            ("cmd.exe".to_string(), format!("/C {raw}"))
        }
    };

    let verb = crate::util::to_wide("runas");
    let file_w = crate::util::to_wide(&file);
    let params_w = crate::util::to_wide(&params);
    let cwd_w = cwd.map(|d| crate::util::to_wide(&d.to_string_lossy()));

    logger.log(&format!(
        "Starte erhoeht (UAC): {file} {params}"
    ));

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file_w.as_ptr(),
            params_w.as_ptr(),
            cwd_w
                .as_ref()
                .map(|v| v.as_ptr())
                .unwrap_or(std::ptr::null()),
            SW_SHOWNORMAL,
        )
    };

    let code = result as isize;
    if code <= 32 {
        return Err(format!(
            "Erhoehtes Starten abgebrochen oder fehlgeschlagen (ShellExecute-Code {code})."
        ));
    }

    Ok(format!("{file} {params} (erhoeht)"))
}

fn require_file(payload: &Payload, base: &Path) -> Result<PathBuf, String> {
    let p = payload.resolved_target(base);
    if !p.is_file() {
        return Err(format!("Datei nicht gefunden: {}", p.display()));
    }
    Ok(p)
}

/// Baut eine cmd.exe-Kommandozeile mit korrekter Quote-Verschachtelung:
/// cmd /C ""C:\pfad mit leerzeichen\x.bat" "arg 1""
fn cmd_line(exe: &Path, args: &[String]) -> String {
    let mut inner = format!("\"{}\"", exe.display());
    for a in args {
        inner.push(' ');
        inner.push_str(&quote(a));
    }
    format!("\"{inner}\"")
}

fn quote(s: &str) -> String {
    if s.is_empty() || s.contains(' ') || s.contains('\t') {
        format!("\"{s}\"")
    } else {
        s.to_string()
    }
}

fn join_quoted(args: &[String]) -> String {
    args.iter()
        .map(|a| quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Zerlegt eine Argument-Zeichenkette und respektiert doppelte Anfuehrungszeichen.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut started = false;

    for c in s.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_args() {
        assert_eq!(
            split_args(r#"-a "b c" d"#),
            vec!["-a".to_string(), "b c".to_string(), "d".to_string()]
        );
        assert_eq!(split_args(""), Vec::<String>::new());
        assert_eq!(split_args(r#""C:\x y\z.exe""#), vec!["C:\\x y\\z.exe".to_string()]);
    }

    #[test]
    fn quotes_paths_with_spaces() {
        assert_eq!(quote("a b"), "\"a b\"");
        assert_eq!(quote("ab"), "ab");
    }
}
