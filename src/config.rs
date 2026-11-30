use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CONFIG_FILE_NAME: &str = "usb-launcher.json";
pub const CONFIG_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PayloadKind {
    Exe,
    Bat,
    PowerShell,
    Cmd,
}

impl Default for PayloadKind {
    fn default() -> Self {
        PayloadKind::Exe
    }
}

impl PayloadKind {
    pub const ALL: [PayloadKind; 4] = [
        PayloadKind::Exe,
        PayloadKind::Bat,
        PayloadKind::PowerShell,
        PayloadKind::Cmd,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PayloadKind::Exe => "Programm (.exe)",
            PayloadKind::Bat => "Batch (.bat / .cmd)",
            PayloadKind::PowerShell => "PowerShell (.ps1)",
            PayloadKind::Cmd => "Eigener Befehl (cmd)",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            PayloadKind::Exe => "Beliebige .exe, wird direkt gestartet.",
            PayloadKind::Bat => "Wird ueber cmd.exe ausgefuehrt.",
            PayloadKind::PowerShell => "Wird mit -ExecutionPolicy Bypass ausgefuehrt.",
            PayloadKind::Cmd => "Freie Kommandozeile, z. B. ipconfig /all > %USB%\\netz.txt",
        }
    }

    pub fn is_command(self) -> bool {
        matches!(self, PayloadKind::Cmd)
    }

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            PayloadKind::Exe => &["exe", "com", "msi"],
            PayloadKind::Bat => &["bat", "cmd"],
            PayloadKind::PowerShell => &["ps1"],
            PayloadKind::Cmd => &[],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Payload {
    pub name: String,
    pub kind: PayloadKind,
    /// Datei (relativ zum Stick) oder bei kind = cmd der komplette Befehl.
    pub target: String,
    pub args: String,
    /// Leer = Ordner der Zieldatei.
    pub cwd: String,
    pub hidden: bool,
    pub wait: bool,
    pub elevated: bool,
    pub delay_ms: u64,
}

impl Default for Payload {
    fn default() -> Self {
        Self {
            name: "Mein Programm".to_string(),
            kind: PayloadKind::Exe,
            target: String::new(),
            args: String::new(),
            cwd: String::new(),
            hidden: false,
            wait: false,
            elevated: false,
            delay_ms: 0,
        }
    }
}

impl Payload {
    pub fn resolved_target(&self, base: &Path) -> PathBuf {
        resolve_path(&self.target, base)
    }

    pub fn resolved_cwd(&self, base: &Path) -> Option<PathBuf> {
        let c = self.cwd.trim();
        if c.is_empty() {
            None
        } else {
            Some(resolve_path(c, base))
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub payload: Payload,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            payload: Payload::default(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Config {
        match std::fs::read(path) {
            Ok(bytes) => {
                // BOM entfernen (z. B. wenn die Datei mit Notepad/PowerShell gespeichert wurde).
                let text = String::from_utf8_lossy(&bytes);
                let text = text.trim_start_matches('\u{feff}');
                serde_json::from_str(text).unwrap_or_default()
            }
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Konfiguration konnte nicht erzeugt werden: {e}"))?;
        std::fs::write(path, text)
            .map_err(|e| format!("Schreiben von {} fehlgeschlagen: {e}", path.display()))
    }
}

pub fn resolve_path(raw: &str, base: &Path) -> PathBuf {
    let expanded = crate::util::expand_usb(raw.trim(), base);
    let p = PathBuf::from(&expanded);
    if p.is_absolute() {
        p
    } else {
        base.join(p)
    }
}
