use crate::config::CONFIG_FILE_NAME;
use std::path::PathBuf;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub letter: char,
    pub root: PathBuf,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
}

impl DriveInfo {
    pub fn display_line(&self) -> String {
        let kind = if self.removable { "USB" } else { "intern" };
        let label = if self.label.is_empty() {
            "(ohne Namen)".to_string()
        } else {
            self.label.clone()
        };
        format!(
            "{}:  {}  [{} · {} · {:.1} GB frei von {:.1} GB]",
            self.letter,
            label,
            kind,
            self.fs,
            self.free as f64 / 1e9,
            self.total as f64 / 1e9
        )
    }

    pub fn is_configured(&self) -> bool {
        self.root.join(CONFIG_FILE_NAME).is_file()
    }
}

pub fn list_drives() -> Vec<DriveInfo> {
    let mut out = Vec::new();
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root_s = format!("{letter}:\\");
            let root_w = crate::util::to_wide(&root_s);

            let drive_type = GetDriveTypeW(root_w.as_ptr());
            if drive_type != DRIVE_REMOVABLE && drive_type != DRIVE_FIXED {
                continue;
            }

            let mut label = [0u16; 261];
            let mut fs = [0u16; 32];
            let mut serial = 0u32;
            let mut max_len = 0u32;
            let mut flags = 0u32;
            let ok = GetVolumeInformationW(
                root_w.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                &mut serial,
                &mut max_len,
                &mut flags,
                fs.as_mut_ptr(),
                fs.len() as u32,
            );
            // Leere Kartenleser / nicht bereite Laufwerke ueberspringen.
            if ok == 0 {
                continue;
            }

            let mut free = 0u64;
            let mut total = 0u64;
            let mut total_free = 0u64;
            let space_ok = GetDiskFreeSpaceExW(
                root_w.as_ptr(),
                &mut free,
                &mut total,
                &mut total_free,
            );
            if space_ok == 0 {
                continue;
            }

            out.push(DriveInfo {
                letter,
                root: PathBuf::from(&root_s),
                label: wide_to_string(&label),
                fs: wide_to_string(&fs),
                total,
                free,
                removable: drive_type == DRIVE_REMOVABLE,
            });
        }
    }

    // USB-Sticks zuerst, danach alphabetisch.
    out.sort_by(|a, b| {
        b.removable
            .cmp(&a.removable)
            .then_with(|| a.letter.cmp(&b.letter))
    });
    out
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}
