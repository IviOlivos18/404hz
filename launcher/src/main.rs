//! Lanzador de 404 Hz: busca la última versión, la instala y abre la app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui::{self, Align2, Color32, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use hz404_launcher::{Manifest, Place};
use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}}, time::{Duration, Instant}};
const BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x19); const WELL: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x11); const LINE: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x41); const INK: Color32 = Color32::from_rgb(0xf5, 0xf0, 0xe8); const DIM: Color32 = Color32::from_rgb(0xa4, 0xa0, 0x9c); const CORAL: Color32 = Color32::from_rgb(0xff, 0x95, 0x76); const MINT: Color32 = Color32::from_rgb(0x8c, 0xdb, 0xc0);

#[derive(Clone, PartialEq)]
enum Step { Look, Get(f32), Opening, Open, Ask(String), Already, Failed { why: String, crash: bool } }
struct Shared { step: Step, new: Option<Manifest>, now: Option<String>, can_back: bool }
struct Launcher { s: Arc<Mutex<Shared>>, leave: Arc<AtomicBool>, busy: Arc<AtomicBool>, agreed: bool, menu: bool }

fn work(ctx: egui::Context, s: Arc<Mutex<Shared>>, leave: Arc<AtomicBool>, busy: Arc<AtomicBool>, look: bool, agreed: bool) {
    if busy.swap(true, Relaxed) { return; } leave.store(false, Relaxed);
    std::thread::spawn(move || {
        let p = Place::new(); let set = |v: Step| { s.lock().unwrap().step = v; ctx.request_repaint(); }; let refresh = || { let i = p.installed(); let mut l = s.lock().unwrap(); l.can_back = i.as_ref().is_some_and(|i| i.before.is_some()); l.now = i.map(|i| i.version); }; refresh();
        let mut found = None; let mut trouble = None;
        if look { set(Step::Look); match p.check() { Ok(m) => { match p.pending(&m) { Ok(Some(_)) if !agreed && let Some(state) = p.running() => { s.lock().unwrap().new = Some(m.clone()); set(Step::Ask(state)); busy.store(false, Relaxed); return; }
            Ok(Some(f)) => { s.lock().unwrap().new = Some(m.clone()); set(Step::Get(0.0)); let r = p.install(&m, f, &|k| { set(Step::Get(k)); !leave.load(Relaxed) }); if let Err(e) = r { trouble = Some(e); } refresh(); } Ok(None) => {} Err(e) => trouble = Some(e) } found = Some(m); } Err(e) => trouble = Some(e) } }
        // Primero se baja y solo entonces se cierra: si falla la descarga, la app sigue abierta.
        if p.running().is_some() { if agreed && trouble.is_none() { if let Err(e) = p.close() { set(Step::Failed { why: e, crash: false }); busy.store(false, Relaxed); return; } } else if agreed { set(Step::Failed { why: trouble.unwrap_or_default(), crash: false }); busy.store(false, Relaxed); return; } else { p.show(); set(Step::Already); std::thread::sleep(Duration::from_millis(1800)); std::process::exit(0); } }
        // Sin red o con la descarga a medias, se abre lo que ya hay.
        if p.installed().is_none() { set(Step::Failed { why: trouble.unwrap_or("No hay nada instalado.".into()), crash: false }); busy.store(false, Relaxed); return; }
        set(Step::Opening); match p.start() { Err(e) => set(Step::Failed { why: e, crash: true }), Ok(mut c) => { let t = Instant::now(); let mut died = false; while t.elapsed() < Duration::from_millis(2500) { if let Ok(Some(x)) = c.try_wait() { died = !x.success(); break; } std::thread::sleep(Duration::from_millis(80)); }
            if died { set(Step::Failed { why: "404 Hz se cerró nada más abrirse.".into(), crash: true }); } else { if let Some(m) = found && let Err(e) = p.renew(&m) { eprintln!("lanzador: {e}"); } set(Step::Open); std::thread::sleep(Duration::from_millis(400)); std::process::exit(0); } } }
        busy.store(false, Relaxed);
    });
}
#[cfg(target_os = "linux")]
mod menu {
    use std::{fs, path::PathBuf};
    fn file() -> Option<PathBuf> { Some(dirs::data_dir()?.join("applications/404hz.desktop")) }
    pub fn missing() -> bool { file().is_some_and(|f| !f.exists()) }
    pub fn add() -> std::io::Result<()> { let f = file().ok_or(std::io::ErrorKind::NotFound)?; let icon = dirs::data_dir().unwrap().join("icons/404hz.png"); for d in [&f, &icon] { fs::create_dir_all(d.parent().unwrap())?; } fs::write(&icon, include_bytes!("../../build/icon.png"))?; let me = std::env::current_exe()?.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""); fs::write(f, format!("[Desktop Entry]\nType=Application\nName=404 Hz\nComment=Tu cabina de DJ\nExec=\"{me}\"\nIcon={}\nCategories=AudioVideo;Audio;\nTerminal=false\n", icon.display())) }
}
#[cfg(not(target_os = "linux"))]
mod menu { pub fn missing() -> bool { false } pub fn add() -> std::io::Result<()> { Ok(()) } }

fn font(s: f32) -> FontId { FontId::proportional(s) }
fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("negrita".into())) }
fn button(ui: &mut Ui, q: Rect, s: &str, main: bool) -> bool { let x = ui.interact(q, ui.scope_id().with(s), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s)); let lit = x.hovered() || x.has_focus(); ui.painter().rect(q, 6.0, if main { CORAL } else { WELL }, Stroke::new(if lit { 1.5 } else { 1.0 }, if lit { INK } else if main { CORAL } else { LINE }), StrokeKind::Inside); ui.painter().text(q.center(), Align2::CENTER_CENTER, s, bold(12.5), if main { WELL } else { INK }); x.clicked() }

impl eframe::App for Launcher {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let q = ui.max_rect(); let ctx = ui.ctx().clone(); let p = ui.painter().clone(); p.rect_filled(q, 0.0, BG); let (step, new, now, can_back) = { let s = self.s.lock().unwrap(); (s.step.clone(), s.new.clone(), s.now.clone(), s.can_back) };
        let t = ui.input(|i| i.time) as f32; let c = q.center().x; let mid = q.top() + 92.0; let moving = !matches!(step, Step::Failed { .. });
        for (k, col) in [CORAL, MINT].iter().enumerate() { let at = |i: usize| -> Pos2 { let u = i as f32 / 90.0; let env = (u * std::f32::consts::PI).sin().powi(2); pos2(q.left() + u * q.width(), mid + (u * 15.0 + t * if k == 0 { 1.4 } else { -1.4 } + k as f32 * 1.7).sin() * env * 34.0) }; for i in 0..90 { let (a, b) = (at(i), at(i + 1)); let far = (((a.x - c).abs() - 110.0) / 90.0).clamp(0.0, 1.0); if far > 0.0 { p.line_segment([a, b], Stroke::new(1.8, col.gamma_multiply(0.65 * far))); } } }
        let a = p.layout_no_wrap("404".into(), bold(56.0), INK); let b = p.layout_no_wrap("Hz".into(), bold(56.0), CORAL); let w = a.size().x + 14.0 + b.size().x; let y = mid - a.size().y / 2.0; let bx = c - w / 2.0 + a.size().x + 14.0; p.galley(pos2(c - w / 2.0, y), a, INK); p.galley(pos2(bx, y), b, CORAL);
        let title = match &step { Step::Look => "Buscando actualizaciones".into(), Step::Get(_) => match (&new, &now) { (Some(m), Some(_)) => format!("Actualizando a la versión {}", m.version), (Some(m), None) => format!("Instalando la versión {}", m.version), _ => "Descargando".into() }, Step::Opening | Step::Open => "Abriendo 404 Hz".into(), Step::Already => "404 Hz ya está abierta".into(), Step::Ask(_) => format!("Hay una versión nueva: {}", new.as_ref().map_or("", |m| &m.version)), Step::Failed { why, .. } => why.clone() };
        let g = p.layout(title, bold(15.0), INK, q.width() - 60.0); p.galley(pos2(c - g.size().x / 2.0, q.top() + 168.0), g, INK);
        let bar = Rect::from_min_size(pos2(q.left() + 50.0, q.top() + 206.0), vec2(q.width() - 100.0, 8.0));
        match &step {
            Step::Get(k) => { p.rect_filled(bar, 4.0, WELL); p.rect_filled(Rect::from_min_size(bar.min, vec2((bar.width() * k).max(8.0), 8.0)), 4.0, CORAL); p.text(pos2(c, bar.bottom() + 16.0), Align2::CENTER_CENTER, format!("{:.0} %", k * 100.0), font(12.0), DIM);
                if let Some(m) = &new { for (i, n) in m.notes.iter().take(3).enumerate() { let g = p.layout_no_wrap(n.chars().take(62).collect(), font(12.0), DIM); p.galley(pos2(c - g.size().x / 2.0, bar.bottom() + 36.0 + i as f32 * 19.0), g, DIM); } }
                if now.is_some() && button(ui, Rect::from_center_size(pos2(c, q.bottom() - 40.0), vec2(230.0, 34.0)), "Ahora no, abrir la mía", false) { self.leave.store(true, Relaxed); } }
            // Al abrir, la app puede tapar esta ventana y dejar de dibujarse: la cierra el hilo de trabajo.
            Step::Look | Step::Opening | Step::Open => { p.rect_filled(bar, 4.0, WELL); let k = (t * 0.7).fract(); let x = bar.left() + (bar.width() + 90.0) * k - 90.0; p.with_clip_rect(bar).rect_filled(Rect::from_min_size(pos2(x, bar.top()), vec2(90.0, 8.0)), 4.0, MINT); }
            Step::Already => {}
            Step::Ask(state) => { let y = q.top() + 204.0; p.text(pos2(c, y), Align2::CENTER_CENTER, "404 Hz está abierta. Para actualizarla hay que cerrarla;", font(12.5), DIM); p.text(pos2(c, y + 18.0), Align2::CENTER_CENTER, "después volverá a abrirse sola.", font(12.5), DIM); let warn = match state.as_str() { "sonando" => "Hay música sonando: se cortará.", "grabando" => "Estás grabando: la grabación se guardará y terminará ahí.", _ => "Tu biblioteca y tus ajustes se guardan." }; p.text(pos2(c, y + 42.0), Align2::CENTER_CENTER, warn, font(12.5), if state == "quieta" { DIM } else { CORAL });
                if button(ui, Rect::from_min_size(pos2(c - 186.0, y + 64.0), vec2(180.0, 36.0)), "Ahora no", false) { std::process::exit(0); } if button(ui, Rect::from_min_size(pos2(c + 6.0, y + 64.0), vec2(180.0, 36.0)), "Actualizar", true) { self.s.lock().unwrap().step = Step::Get(0.0); self.agreed = true; work(ctx.clone(), self.s.clone(), self.leave.clone(), self.busy.clone(), true, true); } }
            Step::Failed { crash, .. } => { let y = q.top() + 226.0; let back = *crash && can_back; let r1 = Rect::from_min_size(pos2(if back { c - 206.0 } else { c - 100.0 }, y), vec2(200.0, 36.0)); if button(ui, r1, "Reintentar", true) { work(ctx.clone(), self.s.clone(), self.leave.clone(), self.busy.clone(), true, self.agreed); } if back && button(ui, Rect::from_min_size(pos2(c + 6.0, y), vec2(200.0, 36.0)), "Volver a la anterior", false) { match Place::new().back() { Ok(()) => work(ctx.clone(), self.s.clone(), self.leave.clone(), self.busy.clone(), false, false), Err(e) => self.s.lock().unwrap().step = Step::Failed { why: e, crash: false } } } }
        }
        let foot = q.bottom() - 16.0; if let Some(v) = &now { p.text(pos2(q.left() + 16.0, foot), Align2::LEFT_CENTER, format!("Versión {v}"), font(11.0), DIM); }
        if self.menu && !matches!(step, Step::Get(_) | Step::Ask(_)) { let r = Rect::from_min_max(pos2(q.right() - 200.0, foot - 11.0), pos2(q.right() - 14.0, foot + 11.0)); let x = ui.interact(r, ui.scope_id().with("menu"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); p.text(r.right_center(), Align2::RIGHT_CENTER, "Añadir al menú de apps", font(11.0), if x.hovered() { INK } else { DIM }); if x.clicked() { if let Err(e) = menu::add() { eprintln!("menú: {e}"); } self.menu = menu::missing(); } }
        if moving { ctx.request_repaint_after(Duration::from_millis(16)); }
    }
}
fn main() -> eframe::Result {
    // La app pregunta con --hay si salió algo nuevo, y con --actualizar llega ya con el permiso de la persona.
    if std::env::args().any(|a| a == "--hay") { let p = Place::new(); if let Ok(m) = p.check() && let Ok(Some(_)) = p.pending(&m) { println!("{}", m.version); for n in m.notes.iter().take(4) { println!("{}", n.replace('\n', " ")); } } return Ok(()); }
    let agreed = std::env::args().any(|a| a == "--actualizar");
    let size = [520.0, 340.0]; let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../build/icon.png")).unwrap_or_default();
    let v = egui::ViewportBuilder::default().with_title("404 Hz Launcher").with_app_id("404hz-launcher").with_inner_size(size).with_min_inner_size(size).with_max_inner_size(size).with_resizable(false).with_icon(icon);
    eframe::run_native("404hz-launcher", eframe::NativeOptions { viewport: v, centered: true, ..Default::default() }, Box::new(move |cc| {
        cc.egui_ctx.set_theme(egui::Theme::Dark); let mut f = egui::FontDefinitions::default(); for (n, b) in [("normal", &include_bytes!("../../native/assets/JetBrainsMono-Regular.ttf")[..]), ("negrita", &include_bytes!("../../native/assets/JetBrainsMono-Bold.ttf")[..])] { f.font_data.insert(n.into(), Arc::new(egui::FontData::from_static(b))); } f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "normal".into()); f.families.insert(FontFamily::Name("negrita".into()), vec!["negrita".into(), "normal".into()]); cc.egui_ctx.set_fonts(f);
        let l = Launcher { s: Arc::new(Mutex::new(Shared { step: Step::Look, new: None, now: None, can_back: false })), leave: Default::default(), busy: Default::default(), agreed, menu: menu::missing() }; work(cc.egui_ctx.clone(), l.s.clone(), l.leave.clone(), l.busy.clone(), true, agreed); Ok(Box::new(l))
    }))
}
