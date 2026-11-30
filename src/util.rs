use std::io::Write;
use std::path::{Path, PathBuf};

/// Ordner, in dem die laufende .exe liegt (= Stick-Wurzel, wenn sie vom Stick gestartet wurde).
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Schreibt auf stdout, ohne zu panicken, wenn kein Konsolenfenster existiert
/// (GUI-Subsystem-Apps haben beim Start über den Explorer kein stdout).
pub fn print_line(msg: &str) {
    let _ = writeln!(std::io::stdout(), "{msg}");
}

pub fn print_help() {
    print_line("USB Launcher");
    print_line("");
    print_line("Aufruf:");
    print_line("  usb-launcher.exe              Startet die Konfigurations-Oberflaeche (Manager)");
    print_line("  usb-launcher.exe --repair     Startet direkt im Reiter 'Stick-Reparatur'");
    print_line("  usb-launcher.exe run          Fuehrt die konfigurierte Aktion still aus");
    print_line("  usb-launcher.exe run --config <datei>");
    print_line("  usb-launcher.exe --help       Diese Hilfe");
    print_line("");
    print_line("Konfiguration: usb-launcher.json neben der .exe (relativ = relativ zur .exe).");
    print_line("Protokoll:     usb-launcher.log neben der .exe.");
}

/// Liest `--flag wert` oder `--flag=wert` aus den Argumenten.
pub fn arg_value(args: &[String], flag: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == flag {
            return it.next().cloned();
        }
        if let Some(rest) = a.strip_prefix(&format!("{flag}=")) {
            return Some(rest.to_string());
        }
    }
    None
}

/// UTF-16-Puffer mit abschliessender Null fuer die Win32-API.
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Schreibt Text mit CRLF-Zeilenenden (schoener fuer .cmd/.ps1/.inf).
pub fn write_text(path: &Path, content: &str) -> Result<(), String> {
    let normalized = content.replace("\r\n", "\n").replace('\n', "\r\n");
    std::fs::write(path, normalized).map_err(|e| format!("Schreiben von {} fehlgeschlagen: {e}", path.display()))
}

/// Liefert den Pfad relativ zu `root`, falls `p` innerhalb von `root` liegt.
/// Windows-Pfade werden case-insensitiv verglichen.
pub fn strip_root(root: &Path, p: &Path) -> Option<PathBuf> {
    let root_s = root.to_string_lossy().replace('/', "\\");
    let mut root_s = root_s.trim_end_matches('\\').to_string();
    if root_s.is_empty() {
        return None;
    }
    root_s.push('\\');

    let p_s = p.to_string_lossy().replace('/', "\\");
    let lower_root = root_s.to_lowercase();
    let lower_p = p_s.to_lowercase();

    if lower_p.starts_with(&lower_root) {
        let rest = &p_s[root_s.len()..];
        let rest = rest.trim_start_matches('\\');
        if rest.is_empty() {
            None
        } else {
            Some(PathBuf::from(rest))
        }
    } else {
        None
    }
}

/// Ersetzt den Platzhalter %USB% durch den Stick-Pfad.
pub fn expand_usb(raw: &str, base: &Path) -> String {
    let base_s = base.to_string_lossy();
    let base_s = base_s.trim_end_matches('\\');
    raw.replace("%USB%", &base_s)
        .replace("%Usb%", &base_s)
        .replace("%usb%", &base_s)
}

/// UTC-Zeitstempel im Format 2026-11-26 14:03:11Z (ohne Extra-Crate).
pub fn timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Prueft, ob die Eingabeaufforderung per Gruppenrichtlinie gesperrt ist
/// (DisableCMD = 1). Auf solchen PCs kann cmd.exe keine Batch-Dateien ausfuehren.
pub fn cmd_disabled() -> bool {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD,
    };

    fn value_is_one(root: *mut core::ffi::c_void, subkey: &str) -> bool {
        use windows_sys::Win32::System::Registry::RegGetValueW;
        let sub = to_wide(subkey);
        let name = to_wide("DisableCMD");
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let rc = unsafe {
            RegGetValueW(
                root,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data as *mut u32 as *mut core::ffi::c_void,
                &mut size,
            )
        };
        rc == 0 && data == 1
    }

    value_is_one(
        HKEY_CURRENT_USER,
        "Software\\Policies\\Microsoft\\Windows\\System",
    ) || value_is_one(
        HKEY_LOCAL_MACHINE,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\System",
    )
}

/// Kopiert einen Ordner rekursiv und liefert die kopierte Byte-Menge.
pub fn copy_dir_all(src: &Path, dst: &Path) -> Result<u64, String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("Ordner {} konnte nicht erstellt werden: {e}", dst.display()))?;

    let mut total = 0u64;
    let entries = std::fs::read_dir(src)
        .map_err(|e| format!("Ordner {} nicht lesbar: {e}", src.display()))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("Eintrag in {} nicht lesbar: {e}", src.display()))?;
        let ty = entry
            .file_type()
            .map_err(|e| format!("Typ von {} nicht lesbar: {e}", entry.path().display()))?;
        let to = dst.join(entry.file_name());

        if ty.is_dir() {
            total += copy_dir_all(&entry.path(), &to)?;
        } else if ty.is_file() {
            total += std::fs::copy(entry.path(), &to).map_err(|e| {
                format!(
                    "Kopieren von {} nach {} fehlgeschlagen: {e}",
                    entry.path().display(),
                    to.display()
                )
            })?;
        }
    }

    Ok(total)
}

/// Startet die eigene .exe erneut mit Adminrechten (UAC-Abfrage).
pub fn relaunch_elevated() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe()
        .map_err(|e| format!("Eigene Programmdatei nicht gefunden: {e}"))?;

    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());

    let ret = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if (ret as isize) <= 32 {
        return Err(
            "Neustart mit Adminrechten wurde abgebrochen (UAC) oder ist fehlgeschlagen."
                .to_string(),
        );
    }
    Ok(())
}

/// Zeigt eine Fehlermeldung auch dann an, wenn kein Konsolenfenster existiert.
pub fn message_box(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let t = to_wide(title);
    let m = to_wide(text);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            m.as_ptr(),
            t.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn strip_root_works_case_insensitive() {
        let root = Path::new("E:\\");
        assert_eq!(
            strip_root(root, Path::new("e:\\payload\\tool.exe")),
            Some(std::path::PathBuf::from("payload\\tool.exe"))
        );
        assert_eq!(strip_root(root, Path::new("C:\\temp\\tool.exe")), None);
    }

    #[test]
    fn expand_usb_replaces_placeholder() {
        let base = Path::new("E:\\");
        assert_eq!(expand_usb("%USB%\\log.txt", base), "E:\\log.txt");
    }

    #[test]
    fn timestamp_has_expected_shape() {
        let ts = timestamp();
        assert_eq!(ts.len(), 20, "{ts}");
        assert!(ts.ends_with('Z'));
    }
}
