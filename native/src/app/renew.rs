//! Trato con el lanzador: decirle si la app está abierta, cerrarse cuando se acepta actualizar y avisar de que hay versión nueva.
use super::*;
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, process::Command, sync::{Mutex, atomic::{AtomicBool, AtomicU8}}};
#[derive(Default)]
struct Mail { close: AtomicBool, show: AtomicBool, busy: AtomicU8, fresh: Mutex<Option<Vec<String>>> }
pub struct Renew { mail: Arc<Mail>, note: Option<PathBuf>, ask: bool, sent: Option<Instant> }
fn place() -> PathBuf { std::env::var_os("HZ404_LAUNCHER_DATA").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_default().join("404hz-launcher")) }
/// El launcher que la abrió o, si se abrió desde su propio icono, el que la instaló.
fn launcher() -> Option<PathBuf> { std::env::var_os("HZ404_LAUNCHER").map(PathBuf::from).or_else(|| std::fs::read_to_string(place().join("lanzador.txt")).ok().map(|s| s.trim().into())).filter(|p| p.is_file()) }
fn answer(s: TcpStream, token: &str, m: &Mail, ctx: &egui::Context) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(2)))?; let mut l = String::new(); BufReader::new((&s).take(200)).read_line(&mut l)?; let Some((t, what)) = l.trim().split_once(' ') else { return Ok(()) }; if t != token { return Ok(()); }
    let r = match what { "estado" => ["quieta", "sonando", "grabando"][m.busy.load(Relaxed) as usize % 3], "cerrar" => { m.close.store(true, Relaxed); "ok" } "mostrar" => { m.show.store(true, Relaxed); "ok" } _ => "?" }; ctx.request_repaint(); (&s).write_all(format!("{r}\n").as_bytes())
}
impl Renew {
    pub fn new(ctx: &egui::Context) -> Self {
        let mail = Arc::new(Mail::default()); let root = place();
        // Solo este equipo puede hablarle, y solo quien pueda leer la nota con la clave.
        let note = (|| { let l = TcpListener::bind(("127.0.0.1", 0)).ok()?; let port = l.local_addr().ok()?.port(); let mut k = [0u8; 16]; getrandom::fill(&mut k).ok()?; let token: String = k.iter().map(|b| format!("{b:02x}")).collect(); std::fs::create_dir_all(&root).ok()?; let f = root.join("abierta.json"); let _ = std::fs::remove_file(&f); let mut o = std::fs::OpenOptions::new(); o.write(true).create_new(true); #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); } o.open(&f).ok()?.write_all(serde_json::json!({ "port": port, "token": token, "pid": std::process::id() }).to_string().as_bytes()).ok()?;
            let (m, c) = (mail.clone(), ctx.clone()); std::thread::spawn(move || for s in l.incoming().flatten() { let _ = answer(s, &token, &m, &c); }); Some(f) })();
        if let Some(l) = launcher() { let (m, c) = (mail.clone(), ctx.clone()); let every = std::env::var("HZ404_CHECK_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(1800); std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(every.min(20))); loop { if let Ok(o) = Command::new(&l).arg("--hay").output() { let v: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect(); if !v.is_empty() { *m.fresh.lock().unwrap() = Some(v); c.request_repaint(); } } std::thread::sleep(Duration::from_secs(every)); } }); }
        Self { mail, note, ask: false, sent: None }
    }
    /// Borra la nota si sigue siendo la nuestra.
    pub fn end(&self) { if let Some(f) = &self.note && std::fs::read_to_string(f).is_ok_and(|s| s.contains(&format!("\"pid\":{}", std::process::id()))) { let _ = std::fs::remove_file(f); } }
}
impl App {
    pub fn renew_tick(&mut self, ctx: &egui::Context) {
        let busy = if self.rec.is_some() { 2 } else { (0..2).any(|d| self.playing(d)) as u8 }; self.x.renew.mail.busy.store(busy, Relaxed);
        if self.x.renew.mail.show.swap(false, Relaxed) { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Focus); }
        if self.x.renew.mail.close.swap(false, Relaxed) { if self.rec.is_some() { self.record(); } if let Err(e) = self.store.save() { self.status = format!("No se cierra: la biblioteca no se pudo guardar: {e}"); return; } ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        if self.x.renew.sent.is_some_and(|t| t.elapsed() > Duration::from_secs(20)) { self.x.renew.sent = None; }
    }
    /// Botón de la barra; solo existe cuando hay versión nueva.
    pub fn renew_button(&mut self, ui: &mut Ui, x: f32, y: f32) {
        if self.x.renew.mail.fresh.lock().unwrap().is_none() { return; } let on = self.x.renew.sent.is_some();
        if button_as(ui, r(x, y - 13.0, 104.0, 26.0), "actualizar", if on { "Preparando…" } else { "Actualizar" }, Look { fill: pal().col[1], ink: pal().well, strong: true, ..flat() }, "Hay una versión nueva de 404 Hz").clicked() && !on { self.x.renew.ask = true; }
    }
    pub fn renew_window(&mut self, ctx: &egui::Context) {
        if !self.x.renew.ask { return; } let Some(v) = self.x.renew.mail.fresh.lock().unwrap().clone() else { return }; let mut go = false; let mut no = ctx.input(|i| i.key_pressed(Key::Escape)); let size = vec2(460.0, 214.0 + v.len().saturating_sub(1).min(4) as f32 * 20.0);
        egui::Window::new("Actualizar").title_bar(false).resizable(false).fixed_size(size).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().line)).corner_radius(10.0).shadow(egui::Shadow { offset: [0, 10], blur: 40, spread: 4, color: Color32::from_black_alpha(150) })).show(ctx, |ui| {
            let (q, _) = ui.allocate_exact_size(size, Sense::hover()); let x = q.left() + 26.0; let w = q.width() - 52.0; text(ui, pos2(x, q.top() + 32.0), Align2::LEFT_CENTER, &format!("404 Hz {} está lista", v[0]), bold(17.0), pal().ink, w); let mut y = q.top() + 62.0;
            for n in v.iter().skip(1).take(4) { text(ui, pos2(x, y), Align2::LEFT_CENTER, &format!("· {n}"), font(12.0), pal().dim, w); y += 20.0; } y += 6.0;
            text(ui, pos2(x, y), Align2::LEFT_CENTER, "La app se cerrará, se actualizará y volverá a abrirse.", font(12.5), pal().ink, w); let warn = if self.rec.is_some() { "Estás grabando: la grabación se guardará y terminará ahí." } else if (0..2).any(|d| self.playing(d)) { "Hay música sonando: se cortará al cerrarla." } else { "Tu biblioteca y tus ajustes se guardan." }; text(ui, pos2(x, y + 22.0), Align2::LEFT_CENTER, warn, font(12.5), if warn.starts_with('T') { pal().dim } else { pal().hot }, w);
            let b = q.bottom() - 58.0; go = button_as(ui, r(q.right() - 26.0 - 180.0, b, 180.0, 36.0), "si-actualizar", "Actualizar", Look { fill: pal().col[0], ink: pal().well, strong: true, font: 13.0, ..flat() }, "").clicked(); no |= button_as(ui, r(q.right() - 26.0 - 180.0 - 130.0, b, 120.0, 36.0), "no-actualizar", "Ahora no", Look { font: 13.0, ..hollow() }, "").clicked();
        });
        if go { self.x.renew.ask = false; match launcher().map(|l| Command::new(l).arg("--actualizar").spawn()) { Some(Ok(mut c)) => { self.x.renew.sent = Some(Instant::now()); std::thread::spawn(move || c.wait()); } _ => self.status = "No se encontró el launcher".into() } } else if no { self.x.renew.ask = false; }
    }
}
