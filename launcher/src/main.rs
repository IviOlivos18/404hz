//! helloscript: muestra los proyectos de Ivi Olivos, los instala, los actualiza y los abre.
//! Con el nombre 404Hz-Launcher solo se ocupa de 404 Hz: es el que ponen sus instaladores.
//! `--abrir ID` va directo a uno; sin nada, enseña la lista.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui::{self, Align2, Color32, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use hz404_launcher::{App, MAIN, Manifest, Place, catalog, known, newer, unhex};
use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}}, time::{Duration, Instant}};
const ANDROID_RELEASE: &str = "https://github.com/IviOlivos18/404hz/releases/tag/android";
const BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x19); const WELL: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x11); const LINE: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x41); const INK: Color32 = Color32::from_rgb(0xf5, 0xf0, 0xe8); const DIM: Color32 = Color32::from_rgb(0xa4, 0xa0, 0x9c); const CORAL: Color32 = Color32::from_rgb(0xff, 0x95, 0x76); const MINT: Color32 = Color32::from_rgb(0x8c, 0xdb, 0xc0);

#[derive(Clone, PartialEq)]
enum Step { Home, Look, Get(f32), Opening, Open, Ask(String), Already, Failed { why: String, crash: bool } }
#[derive(Clone)]
struct Row { app: App, now: Option<String>, new: Option<Result<String, String>> }
struct Shared { rows: Vec<Row>, step: Step, new: Option<Manifest>, now: Option<String>, can_back: bool }
struct Launcher { s: Arc<Mutex<Shared>>, leave: Arc<AtomicBool>, busy: Arc<AtomicBool>, agreed: bool, menu: bool, app: App, direct: bool }

/// Llena la lista: primero lo que ya se sabe y luego lo que diga el servidor.
fn look(ctx: egui::Context, s: Arc<Mutex<Shared>>) {
    std::thread::spawn(move || {
        let fill = |apps: Vec<App>| { let mut l = s.lock().unwrap(); let old = std::mem::take(&mut l.rows); l.rows = apps.into_iter().map(|app| { let new = old.iter().find(|r| r.app.id == app.id).and_then(|r| r.new.clone()); Row { now: Place::new(app.clone()).installed().map(|i| i.version), app, new } }).collect(); drop(l); ctx.request_repaint(); };
        fill(known().apps); if let Ok(c) = catalog() { fill(c.apps); } let apps: Vec<App> = s.lock().unwrap().rows.iter().map(|r| r.app.clone()).collect();
        std::thread::scope(|t| for app in apps { let (s, ctx) = (&s, &ctx); t.spawn(move || { let r = Place::new(app.clone()).check().and_then(|m| if m.files.contains_key(hz404_launcher::PLATFORM) { Ok(m.version) } else { Err("Todavía no está para este sistema".into()) }); if let Some(x) = s.lock().unwrap().rows.iter_mut().find(|x| x.app.id == app.id) { x.new = Some(r); } ctx.request_repaint(); }); });
    });
}
fn work(app: App, ctx: egui::Context, s: Arc<Mutex<Shared>>, leave: Arc<AtomicBool>, busy: Arc<AtomicBool>, look: bool, agreed: bool) {
    if busy.swap(true, Relaxed) { return; } leave.store(false, Relaxed);
    std::thread::spawn(move || {
        let name = app.name.clone(); let p = Place::new(app); let set = |v: Step| { s.lock().unwrap().step = v; ctx.request_repaint(); }; let refresh = || { let i = p.installed(); let mut l = s.lock().unwrap(); l.can_back = i.as_ref().is_some_and(|i| i.before.is_some()); l.now = i.map(|i| i.version); }; refresh();
        let mut found = None; let mut trouble = None;
        if look { set(Step::Look); match p.check() { Ok(m) => { match p.pending(&m) { Ok(Some(_)) if !agreed && let Some(state) = p.running() => { s.lock().unwrap().new = Some(m.clone()); set(Step::Ask(state)); busy.store(false, Relaxed); return; }
            Ok(Some(f)) => { s.lock().unwrap().new = Some(m.clone()); set(Step::Get(0.0)); let r = p.install(&m, f, &|k| { set(Step::Get(k)); !leave.load(Relaxed) }); if let Err(e) = r { trouble = Some(e); } refresh(); } Ok(None) => {} Err(e) => trouble = Some(e) } found = Some(m); } Err(e) => trouble = Some(e) } }
        // Primero se baja y solo entonces se cierra: si falla la descarga, la app sigue abierta.
        if p.running().is_some() { if agreed && trouble.is_none() { if let Err(e) = p.close() { set(Step::Failed { why: e, crash: false }); busy.store(false, Relaxed); return; } } else if agreed { set(Step::Failed { why: trouble.unwrap_or_default(), crash: false }); busy.store(false, Relaxed); return; } else { p.show(); set(Step::Already); std::thread::sleep(Duration::from_millis(1800)); std::process::exit(0); } }
        // Sin red o con la descarga a medias, se abre lo que ya hay.
        if p.installed().is_none() { set(Step::Failed { why: trouble.unwrap_or("No hay nada instalado.".into()), crash: false }); busy.store(false, Relaxed); return; }
        set(Step::Opening); match p.start() { Err(e) => set(Step::Failed { why: e, crash: true }), Ok(mut c) => { let t = Instant::now(); let mut died = false; while t.elapsed() < Duration::from_millis(2500) { if let Ok(Some(x)) = c.try_wait() { died = !x.success(); break; } std::thread::sleep(Duration::from_millis(80)); }
            if died { set(Step::Failed { why: format!("{name} se cerró nada más abrirse."), crash: true }); } else { /* El lanzador nuevo viene siempre con 404 Hz. */ let (main, m) = if p.app.id == MAIN { (p, found) } else { let q = Place::new(App::main()); let m = q.check().ok(); (q, m) }; if let Some(m) = m && let Err(e) = main.renew(&m) { eprintln!("lanzador: {e}"); } set(Step::Open); std::thread::sleep(Duration::from_millis(400)); std::process::exit(0); } } }
        busy.store(false, Relaxed);
    });
}
#[cfg(target_os = "linux")]
mod menu {
    use std::{fs, path::PathBuf};
    fn file() -> Option<PathBuf> { Some(dirs::data_dir()?.join("applications/helloscript.desktop")) }
    pub fn missing() -> bool { file().is_some_and(|f| !f.exists()) }
    pub fn add() -> std::io::Result<()> { let f = file().ok_or(std::io::ErrorKind::NotFound)?; let icon = dirs::data_dir().unwrap().join("icons/helloscript.png"); for d in [&f, &icon] { fs::create_dir_all(d.parent().unwrap())?; } fs::write(&icon, include_bytes!("../icono.png"))?; let me = std::env::current_exe()?.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""); fs::write(f, format!("[Desktop Entry]\nType=Application\nName=helloscript\nComment=404 Hz y el resto de los proyectos de Ivi Olivos\nExec=\"{me}\"\nIcon={}\nCategories=Utility;\nTerminal=false\n", icon.display())) }
}
#[cfg(not(target_os = "linux"))]
mod menu { pub fn missing() -> bool { false } pub fn add() -> std::io::Result<()> { Ok(()) } }

fn font(s: f32) -> FontId { FontId::proportional(s) }
fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("negrita".into())) }
fn button(ui: &mut Ui, q: Rect, s: &str, main: bool) -> bool { let x = ui.interact(q, ui.scope_id().with(s), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s)); let lit = x.hovered() || x.has_focus(); ui.painter().rect(q, 6.0, if main { CORAL } else { WELL }, Stroke::new(if lit { 1.5 } else { 1.0 }, if lit { INK } else if main { CORAL } else { LINE }), StrokeKind::Inside); ui.painter().text(q.center(), Align2::CENTER_CENTER, s, bold(12.5), if main { WELL } else { INK }); x.clicked() }

fn color(a: &App) -> Color32 { let c = unhex(&a.color).filter(|c| c.len() == 3).unwrap_or(vec![0xff, 0x95, 0x76]); Color32::from_rgb(c[0], c[1], c[2]) }
impl Launcher {
    fn go(&mut self, ctx: &egui::Context, look: bool) { work(self.app.clone(), ctx.clone(), self.s.clone(), self.leave.clone(), self.busy.clone(), look, self.agreed); }
    fn list(&mut self, ui: &mut Ui) {
        let q = ui.max_rect(); let p = ui.painter().clone(); let rows = self.s.lock().unwrap().rows.clone(); let t = p.text(pos2(q.left() + 26.0, q.top() + 34.0), Align2::LEFT_CENTER, "helloscript", bold(22.0), INK); p.text(pos2(t.right() + 14.0, q.top() + 36.0), Align2::LEFT_CENTER, match rows.len() { 1 => "1 proyecto".into(), n => format!("{n} proyectos") }, font(12.0), DIM);
        let area = Rect::from_min_max(pos2(q.left() + 18.0, q.top() + 62.0), pos2(q.right() - 18.0, q.bottom() - 34.0)); let mut pick = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0; for w in &rows {
                let (r, _) = ui.allocate_exact_size(vec2(area.width(), 70.0), Sense::hover()); let c = color(&w.app); let p = ui.painter().clone(); p.rect(r, 8.0, WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
                let i = Rect::from_min_size(r.min + vec2(11.0, 11.0), vec2(48.0, 48.0)); p.rect_filled(i, 8.0, c); let mark: String = w.app.name.split_whitespace().next().unwrap_or("").chars().take(3).collect(); p.text(i.center(), Align2::CENTER_CENTER, mark, bold(17.0), WELL);
                let fresh = match (&w.new, &w.now) { (Some(Ok(v)), Some(n)) => newer(v, n), _ => false }; let (say, tone) = match (&w.now, &w.new) { (Some(_), Some(Ok(v))) if fresh => (format!("Versión nueva: {v}"), c), (Some(n), _) => (format!("Versión {n}"), DIM), (None, Some(Ok(v))) => (format!("Sin instalar · {v}"), DIM), (None, Some(Err(e))) => (e.trim_end_matches('.').into(), DIM), (None, None) => ("Buscando".into(), DIM) };
                let line = |y: f32, s: &str, f: FontId, c: Color32| { let mut j = egui::text::LayoutJob::simple_singleline(s.into(), f, c); j.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 72.0 - 128.0); let g = p.layout_job(j); p.galley(pos2(r.left() + 72.0, y - g.size().y / 2.0), g, c); }; line(r.top() + 18.0, &w.app.name, bold(14.5), INK); line(r.top() + 36.0, &w.app.about, font(11.5), DIM); line(r.top() + 53.0, &say, font(11.0), tone);
                let b = Rect::from_min_size(pos2(r.right() - 120.0, r.top() + 18.0), vec2(108.0, 34.0)); ui.push_id(&w.app.id, |ui| if (w.now.is_some() || matches!(w.new, Some(Ok(_)))) && button(ui, b, if fresh { "Actualizar" } else if w.now.is_some() { "Abrir" } else { "Instalar" }, true) { pick = Some(w.app.clone()); });
            } }));
        if let Some(a) = pick { self.app = a; self.direct = false; self.agreed = false; { let mut s = self.s.lock().unwrap(); (s.step, s.new, s.now) = (Step::Look, None, None); } let ctx = ui.ctx().clone(); self.go(&ctx, true); }
    }
    fn home(&mut self, ctx: &egui::Context) { self.s.lock().unwrap().step = Step::Home; look(ctx.clone(), self.s.clone()); }
}
impl eframe::App for Launcher {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let q = ui.max_rect(); let ctx = ui.ctx().clone(); let p = ui.painter().clone(); p.rect_filled(q, 0.0, BG); let (step, new, now, can_back) = { let s = self.s.lock().unwrap(); (s.step.clone(), s.new.clone(), s.now.clone(), s.can_back) };
        let phone = Rect::from_min_size(pos2(q.right() - 112.0, q.top() + 14.0), vec2(98.0, 30.0));
        if button(ui, phone, "Android", false) {
            ctx.open_url(egui::OpenUrl::new_tab(ANDROID_RELEASE));
        }
        let name = self.app.name.clone(); if step == Step::Home { self.list(ui); self.foot(ui, &step); return; } let t = ui.input(|i| i.time) as f32; let c = q.center().x; let mid = q.top() + 92.0; let moving = !matches!(step, Step::Failed { .. });
        for (k, col) in [color(&self.app), MINT].iter().enumerate() { let at = |i: usize| -> Pos2 { let u = i as f32 / 90.0; let env = (u * std::f32::consts::PI).sin().powi(2); pos2(q.left() + u * q.width(), mid + (u * 15.0 + t * if k == 0 { 1.4 } else { -1.4 } + k as f32 * 1.7).sin() * env * 34.0) }; for i in 0..90 { let (a, b) = (at(i), at(i + 1)); let far = (((a.x - c).abs() - 110.0) / 90.0).clamp(0.0, 1.0); if far > 0.0 { p.line_segment([a, b], Stroke::new(1.8, col.gamma_multiply(0.65 * far))); } } }
        let (one, two) = name.split_once(' ').unwrap_or((&name, "")); let size = (13.0 * 56.0 / name.chars().count().max(1) as f32).min(56.0); let a = p.layout_no_wrap(one.into(), bold(size), INK); let b = p.layout_no_wrap(two.into(), bold(size), color(&self.app)); let w = a.size().x + 14.0 + b.size().x; let y = mid - a.size().y / 2.0; let bx = c - w / 2.0 + a.size().x + 14.0; p.galley(pos2(c - w / 2.0, y), a, INK); p.galley(pos2(bx, y), b, CORAL);
        let title = match &step { Step::Home => String::new(), Step::Look => "Buscando actualizaciones".into(), Step::Get(_) => match (&new, &now) { (Some(m), Some(_)) => format!("Actualizando a la versión {}", m.version), (Some(m), None) => format!("Instalando la versión {}", m.version), _ => "Descargando".into() }, Step::Opening | Step::Open => format!("Abriendo {name}"), Step::Already => format!("{name} ya está abierta"), Step::Ask(_) => format!("Hay una versión nueva: {}", new.as_ref().map_or("", |m| &m.version)), Step::Failed { why, .. } => why.clone() };
        let g = p.layout(title, bold(15.0), INK, q.width() - 60.0); p.galley(pos2(c - g.size().x / 2.0, q.top() + 168.0), g, INK);
        let bar = Rect::from_min_size(pos2(q.left() + 50.0, q.top() + 206.0), vec2(q.width() - 100.0, 8.0));
        match &step {
            Step::Get(k) => { p.rect_filled(bar, 4.0, WELL); p.rect_filled(Rect::from_min_size(bar.min, vec2((bar.width() * k).max(8.0), 8.0)), 4.0, CORAL); p.text(pos2(c, bar.bottom() + 16.0), Align2::CENTER_CENTER, format!("{:.0} %", k * 100.0), font(12.0), DIM);
                if let Some(m) = &new { for (i, n) in m.notes.iter().take(3).enumerate() { let g = p.layout_no_wrap(n.chars().take(62).collect(), font(12.0), DIM); p.galley(pos2(c - g.size().x / 2.0, bar.bottom() + 36.0 + i as f32 * 19.0), g, DIM); } }
                if now.is_some() && button(ui, Rect::from_center_size(pos2(c, q.bottom() - 40.0), vec2(230.0, 34.0)), "Ahora no, abrir la mía", false) { self.leave.store(true, Relaxed); } }
            // Al abrir, la app puede tapar esta ventana y dejar de dibujarse: la cierra el hilo de trabajo.
            Step::Look | Step::Opening | Step::Open => { p.rect_filled(bar, 4.0, WELL); let k = (t * 0.7).fract(); let x = bar.left() + (bar.width() + 90.0) * k - 90.0; p.with_clip_rect(bar).rect_filled(Rect::from_min_size(pos2(x, bar.top()), vec2(90.0, 8.0)), 4.0, MINT); }
            Step::Home | Step::Already => {}
            Step::Ask(state) => { let y = q.top() + 204.0; p.text(pos2(c, y), Align2::CENTER_CENTER, format!("{name} está abierta. Para actualizarla hay que cerrarla;"), font(12.5), DIM); p.text(pos2(c, y + 18.0), Align2::CENTER_CENTER, "después volverá a abrirse sola.", font(12.5), DIM); let warn = match state.as_str() { "sonando" => "Hay música sonando: se cortará.", "grabando" => "Estás grabando: la grabación se guardará y terminará ahí.", _ => "Lo que tienes guardado se queda como está." }; p.text(pos2(c, y + 42.0), Align2::CENTER_CENTER, warn, font(12.5), if state == "quieta" { DIM } else { CORAL });
                if button(ui, Rect::from_min_size(pos2(c - 186.0, y + 64.0), vec2(180.0, 36.0)), "Ahora no", false) { if self.direct { std::process::exit(0); } self.home(&ctx); return; } if button(ui, Rect::from_min_size(pos2(c + 6.0, y + 64.0), vec2(180.0, 36.0)), "Actualizar", true) { self.s.lock().unwrap().step = Step::Get(0.0); self.agreed = true; self.go(&ctx, true); } }
            Step::Failed { crash, .. } => { let y = q.top() + 226.0; let back = *crash && can_back; let r1 = Rect::from_min_size(pos2(if back { c - 206.0 } else { c - 100.0 }, y), vec2(200.0, 36.0)); if button(ui, r1, "Reintentar", true) { self.go(&ctx, true); } if back && button(ui, Rect::from_min_size(pos2(c + 6.0, y), vec2(200.0, 36.0)), "Volver a la anterior", false) { match Place::new(self.app.clone()).back() { Ok(()) => { self.agreed = false; self.go(&ctx, false) } Err(e) => self.s.lock().unwrap().step = Step::Failed { why: e, crash: false } } } }
        }
        let foot = q.bottom() - 16.0; if let Some(v) = &now { p.text(pos2(q.left() + 16.0, foot), Align2::LEFT_CENTER, format!("Versión {v}"), font(11.0), DIM); }
        self.foot(ui, &step);
        if moving { ctx.request_repaint_after(Duration::from_millis(16)); }
    }
}
impl Launcher {
    /// Abajo a la derecha: volver a la lista, o añadir el launcher al menú de apps.
    fn foot(&mut self, ui: &mut Ui, step: &Step) {
        let q = ui.max_rect(); let foot = q.bottom() - 16.0; let p = ui.painter().clone(); if *step == Step::Home { p.text(pos2(q.left() + 26.0, foot), Align2::LEFT_CENTER, concat!("Versión ", env!("CARGO_PKG_VERSION")), font(11.0), DIM); }
        if matches!(step, Step::Failed { .. }) && !only() { let r = Rect::from_min_max(pos2(q.right() - 170.0, foot - 11.0), pos2(q.right() - 14.0, foot + 11.0)); let x = ui.interact(r, ui.scope_id().with("lista"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); p.text(r.right_center(), Align2::RIGHT_CENTER, "Ver los proyectos", font(11.0), if x.hovered() { INK } else { DIM }); if x.clicked() { let c = ui.ctx().clone(); self.home(&c); } }
        if self.menu && *step == Step::Home { let r = Rect::from_min_max(pos2(q.right() - 200.0, foot - 11.0), pos2(q.right() - 14.0, foot + 11.0)); let x = ui.interact(r, ui.scope_id().with("menu"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); p.text(r.right_center(), Align2::RIGHT_CENTER, "Añadir al menú de apps", font(11.0), if x.hovered() { INK } else { DIM }); if x.clicked() { if let Err(e) = menu::add() { eprintln!("menú: {e}"); } self.menu = menu::missing(); } }
    }
}
/// Se llama 404hz o 404Hz-Launcher: viene de «Solo 404 Hz».
fn only() -> bool { std::env::current_exe().is_ok_and(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("404hz"))) }
/// El proyecto que viene en la orden: `--abrir ID`, o 404 Hz si la propia 404 Hz pide actualizarse.
fn asked() -> Option<App> { let a: Vec<String> = std::env::args().collect(); match a.iter().position(|x| x == "--abrir").and_then(|i| a.get(i + 1)) { Some(id) => known().apps.into_iter().find(|x| x.id == *id), None => (only() || a.iter().any(|x| x == "--actualizar" || x == "--hay")).then(App::main) } }
fn main() -> eframe::Result {
    // La app pregunta con --hay si salió algo nuevo, y con --actualizar llega ya con el permiso de la persona.
    if std::env::args().any(|a| a == "--hay") { let p = Place::new(asked().unwrap_or_else(App::main)); if let Ok(m) = p.check() && let Ok(Some(_)) = p.pending(&m) { println!("{}", m.version); for n in m.notes.iter().take(4) { println!("{}", n.replace('\n', " ")); } } return Ok(()); }
    let app = asked(); let agreed = std::env::args().any(|a| a == "--actualizar");
    let size = [520.0, 340.0]; let icon = eframe::icon_data::from_png_bytes(include_bytes!("../icono.png")).unwrap_or_default();
    let v = egui::ViewportBuilder::default().with_title(if only() { "404 Hz Launcher" } else { "helloscript" }).with_app_id(if only() { "404hz-launcher" } else { "helloscript" }).with_inner_size(size).with_min_inner_size(size).with_max_inner_size(size).with_resizable(false).with_icon(icon);
    eframe::run_native("404hz-launcher", eframe::NativeOptions { viewport: v, centered: true, ..Default::default() }, Box::new(move |cc| {
        cc.egui_ctx.set_theme(egui::Theme::Dark); let mut f = egui::FontDefinitions::default(); for (n, b) in [("normal", &include_bytes!("../../native/assets/JetBrainsMono-Regular.ttf")[..]), ("negrita", &include_bytes!("../../native/assets/JetBrainsMono-Bold.ttf")[..])] { f.font_data.insert(n.into(), Arc::new(egui::FontData::from_static(b))); } f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "normal".into()); f.families.insert(FontFamily::Name("negrita".into()), vec!["negrita".into(), "normal".into()]); cc.egui_ctx.set_fonts(f);
        let mut l = Launcher { s: Arc::new(Mutex::new(Shared { rows: vec![], step: if app.is_some() { Step::Look } else { Step::Home }, new: None, now: None, can_back: false })), leave: Default::default(), busy: Default::default(), agreed, menu: menu::missing(), direct: app.is_some(), app: app.clone().unwrap_or_else(App::main) }; if app.is_some() { l.go(&cc.egui_ctx, true); } else { look(cc.egui_ctx.clone(), l.s.clone()); } Ok(Box::new(l))
    }))
}
