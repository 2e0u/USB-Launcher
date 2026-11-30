use crate::config::{Config, PayloadKind};
use crate::deploy;
use crate::disk::{self, DiskInfo, RepairAction};
use crate::drives::{self, DriveInfo};
use crate::runner::{self, Logger};
use crate::util;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Info,
    Ok,
    Err,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Setup,
    Repair,
}

const FS_OPTIONS: [&str; 3] = ["FAT32", "exFAT", "NTFS"];

pub struct App {
    cfg: Config,
    cfg_path: PathBuf,
    base_dir: PathBuf,
    drives: Vec<DriveInfo>,
    selected: Option<usize>,
    status: String,
    status_kind: StatusKind,
    copy_payload: bool,
    write_start_cmd: bool,
    write_autorun: bool,
    write_autoplay: bool,
    tx: Sender<(String, StatusKind)>,
    rx: Receiver<(String, StatusKind)>,
    cmd_blocked: bool,
    show_fixed: bool,

    // Stick-Reparatur
    tab: Tab,
    disks: Vec<DiskInfo>,
    disk_sel: Option<usize>,
    disk_tx: Sender<Result<Vec<DiskInfo>, String>>,
    disk_rx: Receiver<Result<Vec<DiskInfo>, String>>,
    disk_loading: bool,
    disk_error: Option<String>,
    admin_checked: bool,
    is_admin: bool,
    vol_letter: Option<char>,
    fs_index: usize,
    volume_label: String,
    full_format: bool,
    confirm_text: String,
    pending: Option<RepairAction>,
}

impl App {
    pub fn new(cfg_path: PathBuf, base_dir: PathBuf, start_repair: bool) -> Self {
        let cfg = Config::load(&cfg_path);
        let drives = drives::list_drives();
        let selected = default_drive(&drives);
        let (tx, rx) = channel();
        let (disk_tx, disk_rx) = channel();
        let status = if default_drive(&drives).is_none() {
            "Kein USB-Stick gefunden. Stick einstecken und \"Aktualisieren\" klicken.".to_string()
        } else {
            "Bereit. Stick waehlen, Aktion festlegen, dann \"Auf USB installieren\".".to_string()
        };

        Self {
            cfg,
            cfg_path,
            base_dir,
            drives,
            selected,
            status,
            status_kind: StatusKind::Info,
            copy_payload: true,
            write_start_cmd: true,
            write_autorun: false,
            write_autoplay: true,
            tx,
            rx,
            cmd_blocked: util::cmd_disabled(),
            show_fixed: false,
            tab: if start_repair { Tab::Repair } else { Tab::Setup },
            disks: Vec::new(),
            disk_sel: None,
            disk_tx,
            disk_rx,
            disk_loading: false,
            disk_error: None,
            admin_checked: false,
            is_admin: false,
            vol_letter: None,
            fs_index: 0,
            volume_label: "BOOT".to_string(),
            full_format: false,
            confirm_text: String::new(),
            pending: None,
        }
    }

    fn selected_drive(&self) -> Option<&DriveInfo> {
        self.selected.and_then(|i| self.drives.get(i))
    }

    fn selected_root(&self) -> Option<PathBuf> {
        self.selected_drive().map(|d| d.root.clone())
    }

    fn selected_disk(&self) -> Option<&DiskInfo> {
        self.disk_sel.and_then(|i| self.disks.get(i))
    }

    fn set_status(&mut self, msg: impl Into<String>, kind: StatusKind) {
        self.status = msg.into();
        self.status_kind = kind;
    }

    fn refresh_drives(&mut self) {
        let keep = self.selected_drive().map(|d| d.letter);
        self.drives = drives::list_drives();
        self.selected = keep
            .and_then(|l| self.drives.iter().position(|d| d.letter == l))
            .or_else(|| default_drive(&self.drives));
    }

    // ------------------------------------------------------------ Einrichten

    fn deploy(&mut self) -> Result<String, String> {
        let idx = self
            .selected
            .ok_or_else(|| "Bitte zuerst ein USB-Laufwerk auswaehlen.".to_string())?;
        let drive = self
            .drives
            .get(idx)
            .cloned()
            .ok_or_else(|| "Laufwerk nicht mehr vorhanden. Bitte aktualisieren.".to_string())?;

        let opts = deploy::DeployOptions {
            copy_payload: self.copy_payload,
            write_start_cmd: self.write_start_cmd,
            write_autorun: self.write_autorun,
            write_autoplay: self.write_autoplay,
        };

        let exe = std::env::current_exe()
            .map_err(|e| format!("Eigene Programmdatei nicht gefunden: {e}"))?;

        let cfg = deploy::deploy(&drive.root, &self.cfg, &self.base_dir, &exe, &opts)?;
        self.cfg = cfg;

        Ok(format!(
            "Fertig. {}: ist eingerichtet. Zum Starten auf einem beliebigen PC: Start.cmd doppelklicken.",
            drive.letter
        ))
    }

    fn save_config(&mut self) -> Result<String, String> {
        self.cfg.save(&self.cfg_path)?;
        Ok(format!(
            "Konfiguration gespeichert: {}",
            self.cfg_path.display()
        ))
    }

    fn run_test(&mut self, ctx: &egui::Context) {
        let base = self.selected_root().unwrap_or_else(|| self.base_dir.clone());
        let payload = self.cfg.payload.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.set_status("Wird gestartet ...", StatusKind::Info);

        std::thread::spawn(move || {
            let logger = Logger::new(&base);
            let msg = match runner::run_payload(&payload, &base, &logger) {
                Ok(desc) => (format!("Ausgefuehrt: {desc}"), StatusKind::Ok),
                Err(e) => (format!("Fehler: {e}"), StatusKind::Err),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    // ------------------------------------------------------------ Reparatur

    fn request_disks(&mut self, ctx: &egui::Context) {
        if self.disk_loading {
            return;
        }
        self.disk_loading = true;
        let tx = self.disk_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(disk::list_disks());
            ctx.request_repaint();
        });
    }

    fn start_repair(&mut self, action: RepairAction, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let disk_tx = self.disk_tx.clone();
        let ctx = ctx.clone();
        let desc = action.describe();

        self.pending = None;
        self.confirm_text.clear();
        self.set_status(format!("Laeuft: {desc}"), StatusKind::Info);

        std::thread::spawn(move || {
            let msg = match action.run() {
                Ok(m) => (m, StatusKind::Ok),
                Err(e) => (format!("Fehler: {e}"), StatusKind::Err),
            };
            let _ = tx.send(msg);
            // Liste neu einlesen, damit Buchstaben/Groessen aktuell sind.
            let _ = disk_tx.send(disk::list_disks());
            ctx.request_repaint();
        });
    }

    fn copy_folder_to_disk(&mut self, ctx: &egui::Context) {
        let letter = match self.vol_letter {
            Some(l) => l,
            None => {
                self.set_status(
                    "Das gewaehlte Volume hat keinen Laufwerksbuchstaben.",
                    StatusKind::Err,
                );
                return;
            }
        };

        let src = match rfd::FileDialog::new().pick_folder() {
            Some(p) => p,
            None => return,
        };

        let dst = PathBuf::from(format!("{letter}:\\"));
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.set_status(
            format!("Kopiere {} nach {letter}: ...", src.display()),
            StatusKind::Info,
        );

        std::thread::spawn(move || {
            let msg = match util::copy_dir_all(&src, &dst) {
                Ok(bytes) => (
                    format!("Kopiert: {:.1} MB nach {letter}:", bytes as f64 / 1e6),
                    StatusKind::Ok,
                ),
                Err(e) => (format!("Fehler beim Kopieren: {e}"), StatusKind::Err),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    // ------------------------------------------------------------ UI

    fn setup_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // ---------------------------------------------------- 1. Laufwerk
        ui.strong("1 - Ziel-USB-Stick");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            let current = match self.selected_drive() {
                Some(d) => d.display_line(),
                None => "- kein USB-Stick -".to_string(),
            };

            egui::ComboBox::from_id_salt("drive_combo")
                .width(540.0)
                .selected_text(current)
                .show_ui(ui, |ui| {
                    let show_fixed = self.show_fixed;
                    let entries: Vec<(usize, String)> = self
                        .drives
                        .iter()
                        .enumerate()
                        .filter(|(_, d)| d.removable || show_fixed)
                        .map(|(i, d)| {
                            let mut s = d.display_line();
                            if d.is_configured() {
                                s.push_str("  [eingerichtet]");
                            }
                            (i, s)
                        })
                        .collect();

                    if entries.is_empty() {
                        ui.label("Kein USB-Stick gefunden.");
                    }
                    for (i, text) in entries {
                        ui.selectable_value(&mut self.selected, Some(i), text);
                    }
                });

            if ui.button("Aktualisieren").clicked() {
                self.refresh_drives();
            }
            ui.checkbox(&mut self.show_fixed, "interne Laufwerke");
        });

        if self.selected_drive().is_none() {
            ui.label(
                egui::RichText::new(
                    "Kein USB-Stick erkannt. Stick einstecken und \"Aktualisieren\" klicken.",
                )
                .color(egui::Color32::from_rgb(240, 170, 90)),
            );
        } else if let Some(d) = self.selected_drive().cloned() {
            let state = if d.is_configured() {
                "Stick ist bereits eingerichtet."
            } else {
                "Stick ist noch leer."
            };
            ui.label(egui::RichText::new(format!("{}: - {}", d.letter, state)).weak());
        }

        ui.add_space(8.0);
        ui.separator();

        // ---------------------------------------------------- 2. Aktion
        ui.add_space(6.0);
        ui.strong("2 - Was soll gestartet werden?");
        ui.add_space(4.0);

        let base_dir = self.base_dir.clone();

        {
            let p = &mut self.cfg.payload;

            ui.horizontal(|ui| {
                ui.label("Typ:");
                egui::ComboBox::from_id_salt("kind_combo")
                    .width(240.0)
                    .selected_text(p.kind.label())
                    .show_ui(ui, |ui| {
                        for k in PayloadKind::ALL {
                            ui.selectable_value(&mut p.kind, k, k.label());
                        }
                    });
                ui.label(egui::RichText::new(p.kind.hint()).weak());
            });

            if self.cmd_blocked && matches!(p.kind, PayloadKind::Bat | PayloadKind::Cmd) {
                ui.label(
                    egui::RichText::new(
                        "Achtung: cmd.exe ist auf diesem PC per Richtlinie gesperrt (DisableCMD). \
                         Batch- und CMD-Aktionen schlagen hier fehl - nimm .exe oder .ps1.",
                    )
                    .color(egui::Color32::from_rgb(240, 170, 90)),
                );
            }

            ui.add_space(2.0);

            if p.kind.is_command() {
                ui.horizontal(|ui| {
                    ui.label("Befehl:");
                    ui.add(
                        egui::TextEdit::singleline(&mut p.target)
                            .hint_text("z. B. ipconfig /all > %USB%\\netz.txt")
                            .desired_width(520.0),
                    );
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label("Datei:");
                    ui.add(
                        egui::TextEdit::singleline(&mut p.target)
                            .hint_text("relativ zum Stick, z. B. payload\\tool.exe")
                            .desired_width(430.0),
                    );
                    if ui.button("Datei waehlen ...").clicked() {
                        if let Some(f) = pick_payload_file(p.kind, &base_dir) {
                            p.target = f.to_string_lossy().to_string();
                        }
                    }
                });
            }

            ui.horizontal(|ui| {
                ui.label("Argumente:");
                ui.add(
                    egui::TextEdit::singleline(&mut p.args)
                        .hint_text("optional, z. B. --silent")
                        .desired_width(520.0),
                );
            });

            ui.horizontal(|ui| {
                ui.label("Arbeitsordner:");
                ui.add(
                    egui::TextEdit::singleline(&mut p.cwd)
                        .hint_text("leer = Ordner der Datei")
                        .desired_width(430.0),
                );
                if ui.button("Ordner waehlen ...").clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_directory(&base_dir).pick_folder() {
                        p.cwd = d.to_string_lossy().to_string();
                    }
                }
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.hidden, "Fenster verstecken");
                ui.checkbox(&mut p.wait, "Auf Beenden warten");
                ui.checkbox(&mut p.elevated, "Als Administrator (UAC-Abfrage)");
            });
            ui.horizontal(|ui| {
                ui.label("Verzoegerung:");
                ui.add(egui::DragValue::new(&mut p.delay_ms).speed(50.0));
                ui.label("ms");
            });
        }

        ui.add_space(8.0);
        ui.separator();

        // ---------------------------------------------------- 3. Schreiben
        ui.add_space(6.0);
        ui.strong("3 - Auf den Stick schreiben");
        ui.add_space(4.0);

        ui.checkbox(
            &mut self.copy_payload,
            "Zieldatei auf den Stick kopieren (nach \\payload\\)",
        );
        ui.checkbox(
            &mut self.write_start_cmd,
            "Start.cmd anlegen (Doppelklick startet die Aktion)",
        );
        ui.checkbox(
            &mut self.write_autorun,
            "autorun.inf anlegen (wirkt nur auf alten Windows-Versionen)",
        );
        ui.checkbox(
            &mut self.write_autoplay,
            "setup-autoplay.ps1 anlegen (AutoPlay-Eintrag fuer diesen PC)",
        );

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Auf USB installieren").clicked() {
                match self.deploy() {
                    Ok(msg) => self.set_status(msg, StatusKind::Ok),
                    Err(e) => self.set_status(format!("Fehler: {e}"), StatusKind::Err),
                }
            }
            if ui.button("Jetzt testen").clicked() {
                self.run_test(ctx);
            }
            if ui.button("Konfiguration speichern").clicked() {
                match self.save_config() {
                    Ok(msg) => self.set_status(msg, StatusKind::Ok),
                    Err(e) => self.set_status(format!("Fehler: {e}"), StatusKind::Err),
                }
            }
        });

        ui.add_space(8.0);
        ui.separator();

        ui.add_space(4.0);
        ui.collapsing("Wichtig: automatisches Starten unter Windows", |ui| {
            ui.label(
                "Windows fuehrt seit Windows 7 keine Programme mehr automatisch von \
                 USB-Sticks aus. autorun.inf wird bei Wechseldatentraegern ignoriert.",
            );
            ui.add_space(4.0);
            ui.label("Was zuverlaessig funktioniert:");
            ui.label("  - Start.cmd auf dem Stick doppelklicken (funktioniert auf jedem PC).");
            ui.label(
                "  - AutoPlay-Eintrag: setup-autoplay.ps1 einmal pro PC ausfuehren, dann \
                 fragt Windows beim Einstecken (einmal 'immer' bestaetigen).",
            );
            ui.add_space(4.0);
            ui.label(
                "Stilles Starten ohne jede Rueckfrage ist unter Windows nur ueber \
                 HID-/BadUSB-Hardware oder Sicherheitsluecken moeglich - das ist hier \
                 bewusst nicht enthalten.",
            );
        });
    }

    fn repair_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.admin_checked {
            self.admin_checked = true;
            self.is_admin = disk::is_elevated();
        }
        if self.disks.is_empty() && !self.disk_loading && self.disk_error.is_none() {
            self.request_disks(ctx);
        }

        ui.strong("Stick-Reparatur");
        ui.label(
            egui::RichText::new(
                "Datentraeger auswaehlen und typische Bootstick-Probleme beheben. \
                 Es werden nur USB-Datentraeger veraendert.",
            )
            .weak(),
        );
        ui.add_space(4.0);

        // Admin-Status
        ui.horizontal(|ui| {
            if self.is_admin {
                ui.label(
                    egui::RichText::new("Administratorrechte aktiv")
                        .color(egui::Color32::from_rgb(120, 210, 120)),
                );
            } else {
                ui.label(
                    egui::RichText::new(
                        "Nicht als Administrator gestartet - Reparaturen sind gesperrt.",
                    )
                    .color(egui::Color32::from_rgb(240, 170, 90)),
                );
                if ui.button("Als Administrator neu starten").clicked() {
                    match util::relaunch_elevated() {
                        Ok(()) => std::process::exit(0),
                        Err(e) => self.set_status(format!("Fehler: {e}"), StatusKind::Err),
                    }
                }
            }
        });

        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.disk_loading, egui::Button::new("Datentraeger neu einlesen"))
                .clicked()
            {
                self.disk_error = None;
                self.request_disks(ctx);
            }
            if self.disk_loading {
                ui.spinner();
                ui.label("lese Datentraeger ...");
            }
        });

        if let Some(err) = &self.disk_error {
            ui.label(
                egui::RichText::new(format!("Datentraeger konnten nicht gelesen werden: {err}"))
                    .color(egui::Color32::from_rgb(240, 120, 120)),
            );
        }

        ui.add_space(6.0);

        // Datentraegerliste
        let entries: Vec<(usize, String, Vec<String>)> = self
            .disks
            .iter()
            .enumerate()
            .map(|(i, d)| {
                (
                    i,
                    d.summary(),
                    d.partitions
                        .iter()
                        .map(DiskInfo::partition_summary)
                        .collect(),
                )
            })
            .collect();

        for (i, title, parts) in entries {
            let selected = self.disk_sel == Some(i);
            if ui.selectable_label(selected, title).clicked() {
                self.disk_sel = Some(i);
            }
            for p in parts {
                ui.label(egui::RichText::new(p).weak());
            }
        }

        if self.disks.is_empty() && !self.disk_loading && self.disk_error.is_none() {
            ui.label("Keine Datentraeger gefunden.");
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Volume-Auswahl
        let letters: Vec<char> = self
            .selected_disk()
            .map(|d| d.letters())
            .unwrap_or_default();

        if let Some(v) = self.vol_letter {
            if !letters.iter().any(|l| l.eq_ignore_ascii_case(&v)) {
                self.vol_letter = letters.first().copied();
            }
        } else {
            self.vol_letter = letters.first().copied();
        }

        ui.horizontal(|ui| {
            ui.label("Volume:");
            match self.vol_letter {
                Some(letter) => {
                    egui::ComboBox::from_id_salt("vol_combo")
                        .width(300.0)
                        .selected_text(format!("{letter}:"))
                        .show_ui(ui, |ui| {
                            for l in &letters {
                                ui.selectable_value(&mut self.vol_letter, Some(*l), format!("{l}:"));
                            }
                        });
                }
                None => {
                    ui.label(
                        egui::RichText::new("kein Volume mit Laufwerksbuchstaben")
                            .color(egui::Color32::from_rgb(240, 170, 90)),
                    );
                }
            }
        });

        let enabled = self.is_admin;
        let letter = self.vol_letter;

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    enabled && letter.is_some(),
                    egui::Button::new("Dateisystem pruefen"),
                )
                .clicked()
            {
                if let Some(l) = letter {
                    self.start_repair(RepairAction::Scan(l), ctx);
                }
            }
            if ui
                .add_enabled(
                    enabled && letter.is_some(),
                    egui::Button::new("Dateisystem reparieren"),
                )
                .clicked()
            {
                if let Some(l) = letter {
                    self.start_repair(RepairAction::SpotFix(l), ctx);
                }
            }
            if ui
                .add_enabled(
                    enabled && letter.is_some(),
                    egui::Button::new("Bootsektor erneuern"),
                )
                .clicked()
            {
                if let Some(l) = letter {
                    self.start_repair(RepairAction::BootSect(l), ctx);
                }
            }
        });

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    enabled && self.selected_disk().is_some(),
                    egui::Button::new("Schreibschutz entfernen"),
                )
                .clicked()
            {
                if let Some(n) = self.selected_disk().map(|d| d.number) {
                    self.start_repair(RepairAction::ClearReadOnly(n), ctx);
                }
            }
            if ui
                .add_enabled(letter.is_some(), egui::Button::new("Ordner kopieren ..."))
                .clicked()
            {
                self.copy_folder_to_disk(ctx);
            }
        });

        ui.add_space(8.0);
        ui.group(|ui| {
            ui.strong("Volume formatieren");
            ui.horizontal(|ui| {
                ui.label("Dateisystem:");
                egui::ComboBox::from_id_salt("fs_combo")
                    .width(110.0)
                    .selected_text(FS_OPTIONS[self.fs_index])
                    .show_ui(ui, |ui| {
                        for (i, fs) in FS_OPTIONS.iter().enumerate() {
                            ui.selectable_value(&mut self.fs_index, i, *fs);
                        }
                    });
                ui.label("Label:");
                ui.add(egui::TextEdit::singleline(&mut self.volume_label).desired_width(120.0));
                ui.checkbox(&mut self.full_format, "vollstaendig");
            });
            if ui
                .add_enabled(
                    enabled && letter.is_some(),
                    egui::Button::new("Volume formatieren (Datenverlust)"),
                )
                .clicked()
            {
                if let Some(l) = letter {
                    self.pending = Some(RepairAction::Format {
                        letter: l,
                        fs: FS_OPTIONS[self.fs_index].to_string(),
                        label: self.volume_label.clone(),
                        full: self.full_format,
                    });
                    self.confirm_text.clear();
                }
            }
        });

        ui.add_space(6.0);
        ui.group(|ui| {
            ui.strong("Bootstick neu aufbauen");
            ui.label(
                egui::RichText::new(
                    "Loescht alle Partitionen, erstellt eine MBR-Partitionstabelle mit einer \
                     aktiven Partition und formatiert sie neu. Danach Boot-Dateien (z. B. den \
                     entpackten ISO-Inhalt) ueber \"Ordner kopieren\" aufspielen.",
                )
                .weak(),
            );
            ui.label(
                egui::RichText::new(
                    "Hinweis: Windows formatiert FAT32 nur bis 32 GB. Fuer groessere Sticks \
                     exFAT/NTFS waehlen (dann kein UEFI-Boot ohne Zusatzschritt).",
                )
                .weak(),
            );
            if ui
                .add_enabled(
                    enabled && self.selected_disk().is_some(),
                    egui::Button::new("Datentraeger neu aufbauen (Datenverlust)"),
                )
                .clicked()
            {
                if let Some(n) = self.selected_disk().map(|d| d.number) {
                    self.pending = Some(RepairAction::Rebuild {
                        disk: n,
                        fs: FS_OPTIONS[self.fs_index].to_string(),
                        label: self.volume_label.clone(),
                    });
                    self.confirm_text.clear();
                }
            }
        });

        // Bestaetigung
        if let Some(action) = self.pending.clone() {
            ui.add_space(8.0);
            egui::Frame::group(ui.style())
                .fill(egui::Color32::from_rgb(60, 24, 24))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("Bestaetigen: {}", action.describe()))
                            .strong()
                            .color(egui::Color32::from_rgb(255, 160, 160)),
                    );
                    ui.label("Alle Daten auf dem Stick werden geloescht.");
                    ui.label("Zum Bestaetigen FORMAT eingeben:");
                    ui.add(egui::TextEdit::singleline(&mut self.confirm_text).desired_width(160.0));
                    ui.horizontal(|ui| {
                        let ok = self.confirm_text.trim().eq_ignore_ascii_case("FORMAT");
                        if ui
                            .add_enabled(ok, egui::Button::new("Endgueltig ausfuehren"))
                            .clicked()
                        {
                            let a = action.clone();
                            self.start_repair(a, ctx);
                        }
                        if ui.button("Abbrechen").clicked() {
                            self.pending = None;
                            self.confirm_text.clear();
                        }
                    });
                });
        }
    }
}

fn default_drive(drives: &[DriveInfo]) -> Option<usize> {
    // Nur echte Wechseldatentraeger automatisch vorauswaehlen - niemals C:\.
    if let Some(i) = drives
        .iter()
        .position(|d| d.removable && d.is_configured())
    {
        return Some(i);
    }
    drives
        .iter()
        .enumerate()
        .filter(|(_, d)| d.removable)
        .max_by_key(|(_, d)| d.total)
        .map(|(i, _)| i)
}

fn pick_payload_file(kind: PayloadKind, base: &Path) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_directory(base);
    let exts = kind.extensions();
    if !exts.is_empty() {
        dialog = dialog.add_filter(kind.label(), exts);
        dialog = dialog.add_filter("Alle Dateien", &["*"]);
    }
    dialog.pick_file()
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok((msg, kind)) = self.rx.try_recv() {
            self.status = msg;
            self.status_kind = kind;
        }

        while let Ok(result) = self.disk_rx.try_recv() {
            self.disk_loading = false;
            match result {
                Ok(list) => {
                    let keep = self.selected_disk().map(|d| d.number);
                    self.disks = list;
                    self.disk_sel = keep
                        .and_then(|n| self.disks.iter().position(|d| d.number == n))
                        .or_else(|| {
                            self.disks
                                .iter()
                                .position(|d| d.is_usb() && !d.is_system())
                        })
                        .or(if self.disks.is_empty() { None } else { Some(0) });
                    self.disk_error = None;
                }
                Err(e) => self.disk_error = Some(e),
            }
        }

        let ctx = root.ctx().clone();

        egui::CentralPanel::default().show(root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.heading("USB Launcher");
                    ui.add_space(16.0);
                    ui.selectable_value(&mut self.tab, Tab::Setup, "Einrichten");
                    ui.selectable_value(&mut self.tab, Tab::Repair, "Stick-Reparatur");
                });
                ui.label(
                    egui::RichText::new(
                        "Portables Startprogramm: Aktion festlegen, auf den Stick schreiben, \
                         ueberall starten - ohne Installation.",
                    )
                    .weak(),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                match self.tab {
                    Tab::Setup => self.setup_ui(ui, &ctx),
                    Tab::Repair => self.repair_ui(ui, &ctx),
                }

                ui.add_space(8.0);
                ui.separator();

                let color = match self.status_kind {
                    StatusKind::Info => egui::Color32::from_rgb(120, 170, 255),
                    StatusKind::Ok => egui::Color32::from_rgb(120, 210, 120),
                    StatusKind::Err => egui::Color32::from_rgb(240, 120, 120),
                };
                ui.label(egui::RichText::new(&self.status).color(color));
            });
        });
    }
}

