//! Mando desde el teléfono: servidor en la red local que solo existe mientras está activado. Cada activación usa una clave nueva.
use super::*;
use serde_json::{Value, json};
use std::{collections::HashSet, io::{BufRead, BufReader, Read, Write}, net::{Ipv4Addr, TcpListener, TcpStream}, sync::{Mutex, atomic::{AtomicBool, AtomicUsize}, mpsc::{Receiver, Sender, SyncSender, sync_channel}}};
const PAGE: &str = include_str!("../../assets/mando.html");
const LIMIT: u64 = 16384;
enum Msg { Cmd(Vec<Value>), Hello, Gone }
struct Hub { token: String, stop: AtomicBool, conns: AtomicUsize, last: Mutex<HashMap<&'static str, String>>, clients: Mutex<Vec<SyncSender<String>>> }
pub struct Phone { hub: Arc<Hub>, port: u16, rx: Receiver<Msg>, pub url: String, qr: Option<(usize, Vec<bool>)>, checked: Instant, sent: Instant, lib: (Option<(u64, usize)>, Instant), held: HashSet<String>, touched: [bool; 2], pub n: usize }

fn lan() -> Vec<Ipv4Addr> {
    let home = |i: &Ipv4Addr| !(i.octets()[0] == 192 && i.octets()[1] == 168 || i.octets()[0] == 10);
    let mut v: Vec<Ipv4Addr> = if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|i| !i.is_loopback() && !["docker", "br-", "veth", "virbr", "tun", "tap", "tailscale", "wg"].iter().any(|p| i.name.starts_with(p))).filter_map(|i| match i.ip() { std::net::IpAddr::V4(a) if !a.is_link_local() => Some(a), _ => None }).collect(); v.sort_by_key(home); v
}
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (a, b)| x | (a ^ b)) == 0 }
fn answer(s: &mut TcpStream, code: &str, kind: &str, body: &str) -> bool { write!(s, "HTTP/1.1 {code}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\r\n{body}", body.len()).is_ok() }
fn event(t: &str, d: &str) -> String { format!("event: {t}\ndata: {d}\n\n") }
fn line(r: &mut impl BufRead, left: &mut u64) -> Option<String> { let mut s = String::new(); let n = r.take(*left).read_line(&mut s).ok()? as u64; *left -= n; (n > 0 && s.ends_with('\n')).then(|| s.trim_end().to_string()) }

/// Una conexión del teléfono: varias peticiones seguidas, o el canal de eventos hasta que se corte.
fn serve(hub: &Hub, mut s: TcpStream, tx: &Sender<Msg>, wake: &(dyn Fn() + Send + Sync)) -> Option<()> {
    s.set_nodelay(true).ok()?; s.set_read_timeout(Some(Duration::from_secs(30))).ok()?; s.set_write_timeout(Some(Duration::from_secs(4))).ok()?; let mut r = BufReader::new(s.try_clone().ok()?);
    while !hub.stop.load(Relaxed) {
        let mut left = LIMIT; let first = line(&mut r, &mut left)?; let mut w = first.split(' '); let (verb, target) = (w.next()?, w.next()?); let mut len = 0u64;
        loop { let h = line(&mut r, &mut left)?; if h.is_empty() { break; } if let Some((k, v)) = h.split_once(':') && k.eq_ignore_ascii_case("content-length") { len = v.trim().parse().ok()?; } }
        let (path, query) = target.split_once('?').unwrap_or((target, "")); let key = query.split('&').find_map(|p| p.strip_prefix("k=")).unwrap_or("");
        if !same(key, &hub.token) { answer(&mut s, "403 Forbidden", "text/plain", "Escanea de nuevo el código QR de 404 Hz."); return None; }
        if len > LIMIT { answer(&mut s, "413 Content Too Large", "text/plain", ""); return None; } let mut body = vec![0; len as usize]; r.read_exact(&mut body).ok()?;
        let fine = match (verb, path) {
            ("GET", "/") => answer(&mut s, "200 OK", "text/html", PAGE),
            ("POST", "/cmd") => match serde_json::from_slice::<Vec<Value>>(&body) { Ok(mut l) => { l.truncate(200); tx.send(Msg::Cmd(l)).ok()?; wake(); s.write_all(b"HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\n\r\n").is_ok() } Err(_) => answer(&mut s, "400 Bad Request", "text/plain", "") },
            ("GET", "/events") => {
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").ok()?; let (etx, erx) = sync_channel(64);
                { let last = hub.last.lock().unwrap(); for (t, d) in last.iter() { let _ = etx.try_send(event(t, d)); } hub.clients.lock().unwrap().push(etx); }
                tx.send(Msg::Hello).ok()?; wake();
                loop { match erx.recv_timeout(Duration::from_secs(1)) { Ok(m) => if s.write_all(m.as_bytes()).is_err() { break; }, Err(std::sync::mpsc::RecvTimeoutError::Timeout) => if s.write_all(b":\n\n").is_err() { break; }, Err(_) => break } }
                drop(erx); let _ = tx.send(Msg::Gone); wake(); return None;
            }
            _ => answer(&mut s, "404 Not Found", "text/plain", ""),
        }; if !fine { return None; }
    } None
}

impl Phone {
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let mut k = [0u8; 12]; getrandom::fill(&mut k).map_err(|e| e.to_string())?; let token: String = k.iter().map(|b| format!("{b:02x}")).collect();
        let l = TcpListener::bind(("0.0.0.0", 8787)).or_else(|_| TcpListener::bind(("0.0.0.0", 0))).map_err(|e| e.to_string())?; let port = l.local_addr().map_err(|e| e.to_string())?.port();
        let hub = Arc::new(Hub { token, stop: AtomicBool::new(false), conns: AtomicUsize::new(0), last: Default::default(), clients: Default::default() }); let (tx, rx) = std::sync::mpsc::channel(); let (h, wake) = (hub.clone(), Arc::new(wake));
        std::thread::spawn(move || for s in l.incoming() {
            if h.stop.load(Relaxed) { break; } let Ok(s) = s else { std::thread::sleep(Duration::from_millis(50)); continue }; if h.conns.load(Relaxed) >= 48 { continue; }
            h.conns.fetch_add(1, Relaxed); let (h, tx, wake) = (h.clone(), tx.clone(), wake.clone()); std::thread::spawn(move || { serve(&h, s, &tx, &*wake); h.conns.fetch_sub(1, Relaxed); });
        });
        let old = Instant::now().checked_sub(Duration::from_secs(9)).unwrap_or_else(Instant::now); let mut p = Self { hub, port, rx, url: String::new(), qr: None, checked: old, sent: old, lib: (None, old), held: HashSet::new(), touched: [false; 2], n: 0 }; p.address(); Ok(p)
    }
    /// Dirección y código QR; se rehacen si cambia la red.
    fn address(&mut self) { self.checked = Instant::now(); let url = lan().first().map(|i| format!("http://{i}:{}/?k={}", self.port, self.hub.token)).unwrap_or_default(); if url != self.url { self.qr = qrcode::QrCode::new(&url).ok().filter(|_| !url.is_empty()).map(|q| (q.width(), q.to_colors().iter().map(|c| *c == qrcode::Color::Dark).collect())); self.url = url; } }
    fn push(&self, t: &'static str, d: String) { let m = event(t, &d); if t != "msg" { self.hub.last.lock().unwrap().insert(t, d); } self.hub.clients.lock().unwrap().retain(|c| c.try_send(m.clone()).is_ok()); }
}
impl Drop for Phone { fn drop(&mut self) { self.hub.stop.store(true, Relaxed); self.hub.clients.lock().unwrap().clear(); let _ = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_millis(300)); } }

impl App {
    fn phone_free(&mut self, p: &mut Phone) { for d in 0..2 { if std::mem::take(&mut p.touched[d]) { self.jog_touch(d, false); } } for id in std::mem::take(&mut p.held) { self.press(&id, false); } }
    pub fn phone_on(&mut self, ctx: &egui::Context) { let c = ctx.clone(); match Phone::start(move || c.request_repaint()) { Ok(p) => self.x.phone = Some(p), Err(e) => self.status = format!("No se pudo activar el teléfono: {e}") } }
    pub fn phone_off(&mut self) { if let Some(mut p) = self.x.phone.take() { self.phone_free(&mut p); } }
    pub fn phone_tick(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.x.phone.take() else { return }; let ids = |m: &Value| m["id"].as_str().unwrap_or("").to_string();
        while let Ok(m) = p.rx.try_recv() { match m {
            Msg::Hello => { p.n += 1; self.status = "Teléfono conectado".into(); } Msg::Gone => { p.n = p.n.saturating_sub(1); self.phone_free(&mut p); self.status = "Teléfono desconectado".into(); } // corte de wifi: suelta todo
            Msg::Cmd(l) => for m in l { let d = match m["n"].as_str() { Some("A") => Some(0), Some("B") => Some(1), _ => None }; let v = m["v"].as_f64().filter(|v| v.is_finite()); match (m["t"].as_str().unwrap_or(""), d, v) {
                ("set", _, Some(v)) => self.set_ctl(&ids(&m), v as f32), ("down", ..) => { let id = ids(&m); self.press(&id, true); p.held.insert(id); } ("up", ..) => { let id = ids(&m); if p.held.remove(&id) { self.press(&id, false); } }
                ("touch", Some(d), Some(v)) => { p.touched[d] = v != 0.0; self.jog_touch(d, v != 0.0); } ("jog", Some(d), Some(v)) => self.jog_turn(d, v.clamp(-2.0, 2.0), false),
                ("load", Some(d), _) => if let Some(t) = self.known(Path::new(&ids(&m))) { if self.playing(d) { p.push("msg", json!(format!("El plato {} está sonando: páusalo antes de cargar", ["A", "B"][d])).to_string()); } else { self.load(d, t); } }, _ => {} } }
        } }
        if p.checked.elapsed() > Duration::from_secs(3) { p.address(); }
        if p.n > 0 {
            if p.sent.elapsed() >= Duration::from_millis(95) { p.sent = Instant::now(); p.push("state", self.phone_state().to_string()); }
            let sig = (self.x.rev, self.files.len()); if p.lib.0 != Some(sig) && p.lib.1.elapsed() > Duration::from_secs(1) { p.lib = (Some(sig), Instant::now()); let mut seen = HashSet::new(); let mut l: Vec<&Track> = self.store.tracks.values().chain(&self.files).filter(|t| !t.bad && seen.insert(&t.path)).collect(); l.sort_by_key(|t| t.title.to_lowercase()); p.push("lib", json!(l.iter().map(|t| json!({ "id": t.path.to_string_lossy(), "title": t.title, "artist": t.artist, "bpm": t.bpm, "key": t.key })).collect::<Vec<_>>()).to_string()); }
            ctx.request_repaint_after(Duration::from_millis(100));
        } self.x.phone = Some(p);
    }
    fn phone_state(&self) -> Value {
        let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()); let mut on = vec![]; let mut v = serde_json::Map::new(); let mut decks = serde_json::Map::new();
        for (d, n) in ["A", "B"].iter().enumerate() {
            for k in ["play", "cue", "sync", "pfl", "fx", "loop1", "loop4", "loop8", "hc1", "hc2", "hc3", "hc4", "hc5", "hc6", "hc7", "hc8"] { let id = format!("{n}.{k}"); if self.lit(&id) { on.push(id); } }
            for k in ["high", "mid", "low", "filter", "vol"] { let id = format!("{n}.{k}"); v.insert(id.clone(), json!(self.ctl(&id))); } v.insert(format!("{n}.pitch"), json!(self.pitch_now(d)));
            let t = self.decks[d].track.as_ref(); decks.insert(n.to_string(), json!({ "title": t.map_or("", |t| &t.title), "artist": t.map_or("", |t| &t.artist), "bpm": t.map_or(0.0, |t| t.bpm * self.sh.deck[d].rate.get()), "pos": if t.is_some() { self.pos(d) / self.sr } else { 0.0 }, "dur": if t.is_some() { self.decks[d].n / self.sr } else { 0.0 } }));
        } for k in ["xfader", "sampvol"] { v.insert(k.into(), json!(self.ctl(k))); }
        json!({ "d": decks, "col": { "A": hex(pal().col[0]), "B": hex(pal().col[1]) }, "pads": PACKS[self.store.pack % 3].2, "v": v, "on": on })
    }
    pub fn phone_tab(&mut self, ui: &mut Ui) {
        
        let Some(p) = &self.x.phone else { if ui.add_sized([210.0, 34.0], egui::Button::new(egui::RichText::new("Activar en el teléfono").strong())).clicked() { let c = ui.ctx().clone(); self.phone_on(&c); } ui.add_space(6.0); ui.weak("Nadie puede conectarse mientras esté desactivado."); return };
        let (url, n) = (p.url.clone(), p.n); let mut off = false; ui.horizontal_top(|ui| {
            if let Some((w, m)) = &p.qr { let (q, _) = ui.allocate_exact_size(vec2(250.0, 250.0), Sense::hover()); ui.painter().rect_filled(q, 6.0, Color32::WHITE); let k = (250.0 / (*w as f32 + 8.0)).floor(); let o = q.center() - egui::Vec2::splat(k * *w as f32 / 2.0); for (i, _) in m.iter().enumerate().filter(|x| *x.1) { ui.painter().rect_filled(r(o.x + (i % w) as f32 * k, o.y + (i / w) as f32 * k, k, k), 0.0, Color32::BLACK); } }
            ui.add_space(10.0); ui.vertical(|ui| {
                if url.is_empty() { ui.colored_label(pal().hot, "Este equipo no está conectado a ninguna red. Conéctalo y el código aparecerá aquí."); } else { ui.label("1. Conecta el teléfono al mismo wifi que este equipo."); ui.label("2. Abre la cámara y apunta al código."); ui.add_space(8.0); if ui.button("Copiar enlace").clicked() { ui.ctx().copy_text(url.clone()); self.status = "Enlace copiado".into(); } }
                ui.add_space(8.0); ui.colored_label(if n > 0 { pal().col[1] } else { pal().hot }, match n { 0 => "Esperando al teléfono…".into(), 1 => "1 teléfono conectado".into(), n => format!("{n} teléfonos conectados") }); ui.add_space(8.0); off = ui.button("Desactivar").clicked(); ui.add_space(8.0);
                ui.weak("Quien tenga el código puede manejar tu música. Al desactivar deja de servir, y la próxima vez será otro."); if !url.is_empty() && n == 0 { ui.weak(format!("Si el teléfono no abre la página, permite el puerto {} en el cortafuegos.", self.x.phone.as_ref().map_or(0, |p| p.port))); }
            }); }); if off { self.phone_off(); }
    }
}
