#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("Dieses Tool ist Windows-only.");

mod config;
mod deploy;
mod disk;
mod drives;
mod runner;
mod ui;
mod util;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let base = util::exe_dir();
    let cfg_path = util::arg_value(&args, "--config")
        .map(PathBuf::from)
        .unwrap_or_else(|| base.join(config::CONFIG_FILE_NAME));

    match args.first().map(|s| s.as_str()) {
        Some("run") | Some("--run") | Some("-r") => run_once(&cfg_path, &base),
        Some("help") | Some("--help") | Some("-h") => {
            util::print_help();
            ExitCode::SUCCESS
        }
        _ => {
            let start_repair = args.iter().any(|a| a == "--repair");
            start_gui(cfg_path, base, start_repair)
        }
    }
}

fn run_once(cfg_path: &Path, base: &Path) -> ExitCode {
    let logger = runner::Logger::new(base);
    let cfg = config::Config::load(cfg_path);

    logger.log(&format!(
        "run gestartet (Konfiguration: {}, Basis: {})",
        cfg_path.display(),
        base.display()
    ));

    if cfg.payload.target.trim().is_empty() {
        logger.log("FEHLER: In der Konfiguration ist keine Aktion hinterlegt.");
        return ExitCode::from(2);
    }

    match runner::run_payload(&cfg.payload, base, &logger) {
        Ok(desc) => {
            logger.log(&format!("OK: {desc}"));
            ExitCode::SUCCESS
        }
        Err(e) => {
            logger.log(&format!("FEHLER: {e}"));
            ExitCode::from(1)
        }
    }
}

fn start_gui(cfg_path: PathBuf, base: PathBuf, start_repair: bool) -> ExitCode {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([860.0, 760.0])
            .with_min_inner_size([660.0, 520.0])
            .with_title("USB Launcher"),
        ..Default::default()
    };

    let result = eframe::run_native(
        "USB Launcher",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(ui::App::new(cfg_path, base, start_repair)) as Box<dyn eframe::App>)
        }),
    );

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let msg = format!("Die Oberflaeche konnte nicht gestartet werden:\n\n{e}");
            util::print_line(&msg);
            util::message_box("USB Launcher", &msg);
            ExitCode::from(1)
        }
    }
}
