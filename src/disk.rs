use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------- Datentypen

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PartitionInfo {
    pub letter: String,
    pub size: u64,
    pub active: bool,
    pub label: String,
    pub fs: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct DiskInfo {
    pub number: u32,
    pub name: String,
    pub size: u64,
    pub bus: String,
    pub style: String,
    pub readonly: bool,
    pub offline: bool,
    pub boot: bool,
    pub system: bool,
    pub partitions: Vec<PartitionInfo>,
}

impl DiskInfo {
    pub fn is_usb(&self) -> bool {
        self.bus.eq_ignore_ascii_case("USB")
    }

    pub fn is_system(&self) -> bool {
        self.boot || self.system
    }

    pub fn letters(&self) -> Vec<char> {
        // Groesste Partition zuerst - die ist fuer Nutzdaten meist die richtige.
        let mut parts: Vec<&PartitionInfo> = self
            .partitions
            .iter()
            .filter(|p| !p.letter.is_empty())
            .collect();
        parts.sort_by(|a, b| b.size.cmp(&a.size));
        parts
            .iter()
            .filter_map(|p| p.letter.chars().next())
            .collect()
    }

    pub fn summary(&self) -> String {
        let mut s = format!(
            "Datentraeger {}  ·  {}  ·  {:.1} GB  ·  {}  ·  {}",
            self.number,
            if self.name.is_empty() {
                "unbekannt"
            } else {
                &self.name
            },
            self.size as f64 / 1e9,
            if self.bus.is_empty() { "?" } else { &self.bus },
            if self.style.is_empty() { "?" } else { &self.style },
        );
        if self.readonly {
            s.push_str("  ·  schreibgeschuetzt");
        }
        if self.offline {
            s.push_str("  ·  offline");
        }
        if self.is_system() {
            s.push_str("  ·  SYSTEM (gesperrt)");
        }
        s
    }

    pub fn partition_summary(p: &PartitionInfo) -> String {
        if p.letter.is_empty() {
            format!(
                "      ohne Laufwerksbuchstaben  ·  {:.1} GB  ·  {}",
                p.size as f64 / 1e9,
                if p.fs.is_empty() { "-" } else { &p.fs }
            )
        } else {
            format!(
                "      {}:  {}  ·  {:.1} GB  ·  {}{}",
                p.letter,
                if p.label.is_empty() { "(ohne Namen)" } else { &p.label },
                p.size as f64 / 1e9,
                if p.fs.is_empty() { "-" } else { &p.fs },
                if p.active { "  ·  aktiv" } else { "" }
            )
        }
    }
}

// ---------------------------------------------------------------- PowerShell

/// Fuehrt ein PowerShell-Skript aus und liefert stdout.
pub fn run_ps(script: &str) -> Result<String, String> {
    let full = format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8\r\n{script}");

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &full,
    ]);
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("PowerShell konnte nicht gestartet werden: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();

    if !out.status.success() {
        let detail = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        return Err(format!("PowerShell-Fehler: {detail}"));
    }

    Ok(stdout)
}

const LIST_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$disks = Get-Disk | ForEach-Object {
    $d = $_
    $parts = @(Get-Partition -DiskNumber $d.Number | ForEach-Object {
        $p = $_
        $v = $null
        if ($p.DriveLetter) { $v = Get-Volume -DriveLetter $p.DriveLetter }
        [pscustomobject]@{
            letter = $(if ($p.DriveLetter) { [string]$p.DriveLetter } else { '' })
            size   = [uint64]$p.Size
            active = [bool]$p.IsActive
            label  = $(if ($v) { [string]$v.FileSystemLabel } else { '' })
            fs     = $(if ($v) { [string]$v.FileSystem } else { '' })
        }
    })
    [pscustomobject]@{
        number     = [uint32]$d.Number
        name       = [string]$d.FriendlyName
        size       = [uint64]$d.Size
        bus        = [string]$d.BusType
        style      = [string]$d.PartitionStyle
        readonly   = [bool]$d.IsReadOnly
        offline    = [bool]$d.IsOffline
        boot       = [bool]$d.IsBoot
        system     = [bool]$d.IsSystem
        partitions = $parts
    }
}
ConvertTo-Json -InputObject @($disks) -Depth 6 -Compress
"#;

pub fn list_disks() -> Result<Vec<DiskInfo>, String> {
    let out = run_ps(LIST_SCRIPT)?;
    let trimmed = out.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Ok(Vec::new());
    }
    serde_json::from_str::<Vec<DiskInfo>>(trimmed)
        .map_err(|e| format!("Datentraegerliste nicht lesbar: {e}"))
}

pub fn is_elevated() -> bool {
    let script = "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)";
    run_ps(script)
        .map(|s| s.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

// ---------------------------------------------------------------- Aktionen

#[derive(Clone, Debug)]
pub enum RepairAction {
    Scan(char),
    SpotFix(char),
    ClearReadOnly(u32),
    BootSect(char),
    Format {
        letter: char,
        fs: String,
        label: String,
        full: bool,
    },
    Rebuild {
        disk: u32,
        fs: String,
        label: String,
    },
}

impl RepairAction {
    pub fn describe(&self) -> String {
        match self {
            RepairAction::Scan(l) => format!("Dateisystem pruefen ({l}:, Scan)"),
            RepairAction::SpotFix(l) => format!("Dateisystem reparieren ({l}:, SpotFix)"),
            RepairAction::ClearReadOnly(n) => {
                format!("Schreibschutz von Datentraeger {n} entfernen")
            }
            RepairAction::BootSect(l) => {
                format!("Windows-Bootsektor erneuern ({l}:, bootsect /nt60)")
            }
            RepairAction::Format {
                letter,
                fs,
                label,
                full,
            } => format!(
                "{}: formatieren ({fs}{}, Label \"{label}\")",
                letter,
                if *full { ", vollstaendig" } else { ", schnell" }
            ),
            RepairAction::Rebuild { disk, fs, label } => format!(
                "Datentraeger {disk} neu aufbauen: Partitionstabelle MBR + FAT32-Partition ({fs}, Label \"{label}\")"
            ),
        }
    }

    pub fn run(&self) -> Result<String, String> {
        match self {
            RepairAction::Scan(l) => {
                run_ps(&format!(
                    "$ErrorActionPreference='Stop'\r\nRepair-Volume -DriveLetter {l} -Scan | Out-String"
                ))?;
                Ok(format!("Pruefung von {l}: abgeschlossen (Ergebnis siehe unten)."))
            }
            RepairAction::SpotFix(l) => {
                let out = run_ps(&format!(
                    "$ErrorActionPreference='Stop'\r\nRepair-Volume -DriveLetter {l} -SpotFix | Out-String"
                ))?;
                Ok(format!("{l}: repariert. {}", out.trim()))
            }
            RepairAction::ClearReadOnly(n) => {
                run_ps(&format!(
                    "$ErrorActionPreference='Stop'\r\n\
                     Set-Disk -Number {n} -IsReadOnly $false\r\n\
                     Set-Disk -Number {n} -IsOffline $false\r\n\
                     Get-Partition -DiskNumber {n} -ErrorAction SilentlyContinue | ForEach-Object {{ \
                     Set-Partition -DiskNumber {n} -PartitionNumber $_.PartitionNumber -IsReadOnly $false }}\r\n\
                     'ok'"
                ))?;
                Ok(format!("Schreibschutz von Datentraeger {n} entfernt."))
            }
            RepairAction::BootSect(l) => {
                let mut cmd = Command::new("bootsect.exe");
                cmd.args(["/nt60", &format!("{l}:"), "/force", "/mbr"]);
                cmd.creation_flags(CREATE_NO_WINDOW);
                let out = cmd
                    .output()
                    .map_err(|e| format!("bootsect.exe konnte nicht gestartet werden: {e}"))?;
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                if !out.status.success() {
                    return Err(format!("bootsect meldet einen Fehler: {}", text.trim()));
                }
                Ok(format!("Bootsektor von {l}: erneuert. {}", text.trim()))
            }
            RepairAction::Format {
                letter,
                fs,
                label,
                full,
            } => {
                ensure_volume_is_usb(*letter)?;
                let full_switch = if *full { "-Full" } else { "" };
                let out = run_ps(&format!(
                    "$ErrorActionPreference='Stop'\r\n\
                     Format-Volume -DriveLetter {letter} -FileSystem {fs} -NewFileSystemLabel '{}' \
                     -Confirm:$false -Force {full_switch} | Out-String",
                    ps_escape(label)
                ))?;
                Ok(format!("{letter}: wurde als {fs} formatiert. {}", out.trim()))
            }
            RepairAction::Rebuild { disk, fs, label } => {
                ensure_disk_is_usb(*disk)?;
                let out = run_ps(&format!(
                    "$ErrorActionPreference='Stop'\r\n\
                     $d = Get-Disk -Number {disk}\r\n\
                     if ($d.IsBoot -or $d.IsSystem) {{ throw 'Systemdatentraeger - abgebrochen.' }}\r\n\
                     Clear-Disk -Number {disk} -RemoveData -RemoveOEM -Confirm:$false\r\n\
                     $d = Get-Disk -Number {disk}\r\n\
                     if ($d.PartitionStyle -eq 'RAW') {{ Initialize-Disk -Number {disk} -PartitionStyle MBR -Confirm:$false }}\r\n\
                     $p = New-Partition -DiskNumber {disk} -UseMaximumSize -AssignDriveLetter\r\n\
                     Format-Volume -Partition $p -FileSystem {fs} -NewFileSystemLabel '{}' -Confirm:$false -Force | Out-Null\r\n\
                     Set-Partition -DiskNumber {disk} -PartitionNumber $p.PartitionNumber -IsActive $true\r\n\
                     \"fertig:$($p.DriveLetter)\"",
                    ps_escape(label)
                ))?;
                let letter = out
                    .trim()
                    .strip_prefix("fertig:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if letter.is_empty() {
                    Ok(format!("Datentraeger {disk} neu aufgebaut (ohne Laufwerksbuchstaben)."))
                } else {
                    Ok(format!("Datentraeger {disk} neu aufgebaut als {letter}: ({fs})."))
                }
            }
        }
    }
}

/// Maskiert einfache Anfuehrungszeichen fuer PowerShell-Single-Quoted-Strings.
fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

fn ensure_volume_is_usb(letter: char) -> Result<(), String> {    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    if sys
        .chars()
        .next()
        .map(|c| c.eq_ignore_ascii_case(&letter))
        .unwrap_or(false)
    {
        return Err("Das Systemlaufwerk kann nicht formatiert werden.".to_string());
    }

    let disks = list_disks()?;
    let disk = disks
        .iter()
        .find(|d| d.letters().iter().any(|l| l.eq_ignore_ascii_case(&letter)))
        .ok_or_else(|| format!("{letter}: konnte keinem Datentraeger zugeordnet werden."))?;

    if disk.is_system() {
        return Err(format!(
            "{letter}: liegt auf dem Systemdatentraeger {}. Abgebrochen.",
            disk.number
        ));
    }
    if !disk.is_usb() {
        return Err(format!(
            "{letter}: liegt auf Datentraeger {} (Bus: {}). Aus Sicherheitsgruenden werden nur \
             USB-Datentraeger formatiert.",
            disk.number, disk.bus
        ));
    }
    Ok(())
}

fn ensure_disk_is_usb(number: u32) -> Result<(), String> {
    let disks = list_disks()?;
    let disk = disks
        .iter()
        .find(|d| d.number == number)
        .ok_or_else(|| format!("Datentraeger {number} nicht gefunden."))?;

    if disk.is_system() {
        return Err(format!(
            "Datentraeger {number} ist der Systemdatentraeger. Abgebrochen."
        ));
    }
    if !disk.is_usb() {
        return Err(format!(
            "Datentraeger {number} ist kein USB-Geraet (Bus: {}). Aus Sicherheitsgruenden \
             abgebrochen.",
            disk.bus
        ));
    }
    Ok(())
}
