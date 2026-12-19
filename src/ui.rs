//! The Picquick window.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};
use rayon::prelude::*;

use crate::convert::{self, Options, Probe};
use crate::formats::{self, Format};
use crate::{installer, integration};

const AUTO_CLOSE_KEY: &str = "auto_close";
const QUALITY_KEY: &str = "quality";
const AUTO_CLOSE_DELAY: Duration = Duration::from_millis(1500);

enum Status {
    Pending,
    Working,
    Done(PathBuf),
    Failed(String),
}

struct Item {
    path: PathBuf,
    probe: Result<Probe, String>,
    status: Status,
}

impl Item {
    fn new(path: PathBuf) -> Self {
        let probe = convert::probe(&path).map_err(|e| format!("{e:#}"));
        Self { path, probe, status: Status::Pending }
    }

    fn file_name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

enum Msg {
    NewFile(PathBuf),
    Finished(usize, Result<PathBuf, String>),
}

struct App {
    items: Vec<Item>,
    rx: Receiver<Msg>,
    tx: mpsc::Sender<Msg>,
    quality: u8,
    auto_close: bool,
    last_target: Option<&'static Format>,
    finished_at: Option<Instant>,
    setup_message: Option<SetupMessage>,
}

pub struct SetupMessage {
    text: String,
    error: bool,
}

impl SetupMessage {
    pub fn ok(text: impl Into<String>) -> Self {
        Self { text: text.into(), error: false }
    }
    pub fn err(text: impl Into<String>) -> Self {
        Self { text: text.into(), error: true }
    }
}

/// The converter window for `files`.
pub fn run(files: Vec<PathBuf>, incoming: Option<Receiver<PathBuf>>) -> eframe::Result {
    run_inner(files, incoming, None)
}

/// The install/status window shown when Picquick is opened with no files.
pub fn run_setup(message: Option<SetupMessage>) -> eframe::Result {
    run_inner(Vec::new(), None, message)
}

fn run_inner(
    files: Vec<PathBuf>,
    incoming: Option<Receiver<PathBuf>>,
    setup_message: Option<SetupMessage>,
) -> eframe::Result {
    let setup_height = if cfg!(windows) { 320.0 } else { 230.0 };
    let height = if files.is_empty() { setup_height } else { 340.0 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Picquick — Convert Image Format")
            .with_inner_size([460.0, height])
            .with_min_inner_size([360.0, 220.0])
            .with_app_id("picquick"),
        ..Default::default()
    };

    eframe::run_native(
        "Picquick",
        options,
        Box::new(move |cc| {
            let (tx, rx) = mpsc::channel();

            // Relay files forwarded by other launches into the UI thread.
            if let Some(incoming) = incoming {
                let tx = tx.clone();
                let ctx = cc.egui_ctx.clone();
                std::thread::spawn(move || {
                    for path in incoming {
                        if tx.send(Msg::NewFile(path)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                });
            }

            let storage = cc.storage;
            let get = |k: &str| storage.and_then(|s| s.get_string(k));
            Ok(Box::new(App {
                items: files.into_iter().map(Item::new).collect(),
                rx,
                tx,
                quality: get(QUALITY_KEY).and_then(|v| v.parse().ok()).unwrap_or(90),
                auto_close: get(AUTO_CLOSE_KEY).map(|v| v == "true").unwrap_or(true),
                last_target: None,
                finished_at: None,
                setup_message,
            }))
        }),
    )
}

impl App {
    fn busy(&self) -> bool {
        self.items.iter().any(|i| matches!(i.status, Status::Working))
    }

    fn pending(&self) -> usize {
        self.items.iter().filter(|i| matches!(i.status, Status::Pending)).count()
    }

    /// The format shared by all pending inputs, if any; dimmed in the picker.
    fn common_source(&self) -> Option<&'static Format> {
        let mut fmts = self
            .items
            .iter()
            .filter(|i| matches!(i.status, Status::Pending))
            .map(|i| i.probe.as_ref().ok().and_then(|p| p.format).and_then(formats::from_image_format));
        let first = fmts.next()??;
        fmts.all(|f| f == Some(first)).then_some(first)
    }

    fn start(&mut self, target: &'static Format, ctx: &egui::Context) {
        self.last_target = Some(target);
        self.finished_at = None;
        let jobs: Vec<(usize, PathBuf)> = self
            .items
            .iter_mut()
            .enumerate()
            .filter(|(_, i)| matches!(i.status, Status::Pending))
            .map(|(n, i)| {
                i.status = Status::Working;
                (n, i.path.clone())
            })
            .collect();
        let opts = Options { quality: self.quality };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            jobs.into_par_iter().for_each(|(n, path)| {
                let res = convert::convert(&path, target, &opts).map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::Finished(n, res));
                ctx.request_repaint();
            });
        });
    }

    fn handle_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::NewFile(path) => {
                    if !self.items.iter().any(|i| i.path == path) {
                        self.items.push(Item::new(path));
                        self.finished_at = None;
                    }
                }
                Msg::Finished(n, res) => {
                    self.items[n].status = match res {
                        Ok(p) => Status::Done(p),
                        Err(e) => Status::Failed(e),
                    };
                    if !self.busy() && self.pending() == 0 {
                        self.finished_at = Some(Instant::now());
                    }
                }
            }
        }
    }

    fn files_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
            for item in &self.items {
                ui.horizontal(|ui| {
                    match &item.status {
                        Status::Pending => ui.label(RichText::new("•").weak()),
                        Status::Working => ui.spinner(),
                        Status::Done(_) => ui.label(RichText::new("✔").color(Color32::from_rgb(60, 170, 90))),
                        Status::Failed(_) => ui.label(RichText::new("✖").color(Color32::from_rgb(220, 70, 70))),
                    };
                    let name = ui.label(RichText::new(item.file_name()).strong());
                    name.on_hover_text(item.path.display().to_string());
                    match (&item.status, &item.probe) {
                        (Status::Done(out), _) => {
                            let out_name = out.file_name().unwrap_or_default().to_string_lossy();
                            ui.label(RichText::new(format!("saved as {out_name}")).weak());
                        }
                        (Status::Failed(e), _) | (_, Err(e)) => {
                            ui.label(RichText::new(e).color(Color32::from_rgb(220, 70, 70)).small());
                        }
                        (_, Ok(p)) => {
                            let fmt = p.format.and_then(formats::from_image_format).map(|f| f.name).unwrap_or("?");
                            ui.label(RichText::new(format!("{fmt} · {}×{}", p.width, p.height)).weak());
                        }
                    }
                });
            }
        });
    }

    fn picker_ui(&mut self, ui: &mut egui::Ui) {
        let source = self.common_source();
        let enabled = !self.busy() && self.pending() > 0;
        ui.label(RichText::new("Convert to:").strong());
        ui.add_space(4.0);

        let mut chosen = None;
        let cols = 4;
        let spacing = ui.spacing().item_spacing.x;
        let w = ((ui.available_width() - spacing * (cols as f32 - 1.0)) / cols as f32).floor();
        egui::Grid::new("formats").spacing([spacing, spacing]).show(ui, |ui| {
            for (n, f) in formats::writable().enumerate() {
                let is_source = Some(f) == source;
                let text = RichText::new(f.name).size(16.0);
                let text = if is_source { text.weak() } else { text };
                let btn = egui::Button::new(text).min_size(egui::vec2(w, 36.0));
                let resp = ui.add_enabled(enabled, btn).on_hover_text(f.note);
                if resp.clicked() {
                    chosen = Some(f);
                }
                if (n + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Quality (JPEG/AVIF):");
            ui.add(egui::Slider::new(&mut self.quality, 1..=100));
        });

        if let Some(f) = chosen {
            self.start(f, ui.ctx());
        }
    }

    fn setup_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Picquick");
        ui.add_space(4.0);

        if let Some(msg) = &self.setup_message {
            let color = if msg.error { Color32::from_rgb(220, 70, 70) } else { Color32::from_rgb(60, 170, 90) };
            let icon = if msg.error { "✖" } else { "✔" };
            ui.label(RichText::new(format!("{icon} {}", msg.text)).color(color).size(15.0));
        } else if integration::is_installed() {
            ui.label(RichText::new("✔ Picquick is installed.").size(15.0));
            ui.label(format!("Right-click any image and choose “{}”.", integration::MENU_LABEL));
        } else {
            ui.label("Picquick isn't in the right-click menu yet.");
        }
        if cfg!(windows) && integration::is_installed() {
            windows11_tip(ui);
        }
        ui.add_space(14.0);

        ui.horizontal(|ui| {
            if integration::is_installed() {
                if ui.button("Uninstall Picquick").clicked() {
                    self.setup_message = Some(match installer::uninstall() {
                        Ok(()) => SetupMessage::ok("Picquick has been uninstalled. You can close this window."),
                        Err(e) => SetupMessage::err(format!("Uninstall failed: {e:#}")),
                    });
                }
            } else if ui.button("Install Picquick").clicked() {
                self.setup_message = Some(match installer::install() {
                    Ok(_) => SetupMessage::ok(format!("Installed. Right-click any image and choose “{}”.", integration::MENU_LABEL)),
                    Err(e) => SetupMessage::err(format!("Install failed: {e:#}")),
                });
            }
            if ui.button("Close").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.add_space(14.0);
        ui.label(RichText::new("Tip: you can also drop image files onto this window.").weak());
    }

    fn first_output(&self) -> Option<&Path> {
        self.items.iter().find_map(|i| match &i.status {
            Status::Done(p) => Some(p.as_path()),
            _ => None,
        })
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_messages();

        // Drag-and-drop adds files.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        for p in dropped {
            let _ = self.tx.send(Msg::NewFile(p));
            ctx.request_repaint();
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let all_ok = !self.items.is_empty()
            && self.items.iter().all(|i| matches!(i.status, Status::Done(_)));
        if let Some(t) = self.finished_at {
            if self.auto_close && all_ok {
                let left = AUTO_CLOSE_DELAY.saturating_sub(t.elapsed());
                if left.is_zero() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    ctx.request_repaint_after(left);
                }
            }
        }

        if !self.items.is_empty() {
            egui::Panel::bottom("footer").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.auto_close, "Close when done");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if let Some(out) = self.first_output() {
                            if ui.button("Show in folder").clicked() {
                                let _ = opener::reveal(out);
                            }
                        }
                    });
                });
                ui.add_space(4.0);
            });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if self.items.is_empty() {
                self.setup_ui(ui);
                return;
            }
            let n = self.items.len();
            ui.label(RichText::new(if n == 1 { "1 image".into() } else { format!("{n} images") }).weak());
            self.files_ui(ui);
            ui.separator();
            if self.pending() > 0 || self.busy() {
                self.picker_ui(ui);
            } else if let Some(t) = self.last_target {
                let failed = self.items.iter().filter(|i| matches!(i.status, Status::Failed(_))).count();
                ui.add_space(8.0);
                if failed == 0 {
                    ui.label(RichText::new(format!("Done — saved as {} next to the originals.", t.name)).size(16.0));
                } else {
                    ui.label(format!("{} converted, {failed} failed.", n - failed));
                }
            }
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(AUTO_CLOSE_KEY, self.auto_close.to_string());
        storage.set_string(QUALITY_KEY, self.quality.to_string());
    }
}

/// The new Windows 11 context menu hides classic (unsigned) shell verbs;
/// tell the user how to reach ours.
fn windows11_tip(ui: &mut egui::Ui) {
    ui.add_space(10.0);
    egui::Frame::new()
        .fill(Color32::from_rgb(38, 44, 60))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(79, 142, 247)))
        .corner_radius(6)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Windows 11 tip").strong());
            ui.label(format!(
                "Hold Shift while you right-click an image (or press Shift+F10) \
                 to open the classic menu, where you'll find “{}”.",
                integration::MENU_LABEL
            ));
        });
}
