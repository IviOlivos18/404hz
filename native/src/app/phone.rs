//! Mando desde el teléfono: servidor en la red local que solo existe mientras está activado. La clave se guarda para que tu teléfono vuelva a entrar solo; «Cambiar código» echa a todos.
use super::*;
use serde_json::{Value, json};
use std::{collections::HashSet, io::{BufRead, BufReader, Read, Write}, net::{Ipv4Addr, TcpListener, TcpStream}, sync::{Mutex, atomic::{AtomicBool, AtomicUsize}, mpsc::{Receiver, Sender, SyncSender, sync_channel}}};
const PAGE: &str = include_str!("../../assets/mando.html");
const LIMIT: u64 = 16384;
/// Puertos del mando: el primero libre. Son fijos para que el permiso del cortafuegos valga siempre.
const PORTS: std::ops::RangeInclusive<u16> = 8787..=8789;
/// Redes de casa. Internet no entra aquí, y el permiso sirve en cualquier wifi.
const HOMES: [&str; 3] = ["192.168.0.0/16", "10.0.0.0/8", "172.16.0.0/12"];
/// Se guarda al dar el permiso: en Ubuntu y Debian las reglas de ufw no se pueden leer sin ser administrador.
fn allowed_file() -> PathBuf { Store::file().with_file_name("telefono-permitido") }
/// ¿ufw (Linux) está activo y sin el permiso del mando?
fn ufw_walled(dir: &Path, marked: bool) -> bool {
    if !std::fs::read_to_string(dir.join("ufw.conf")).unwrap_or_default().lines().any(|l| l.trim().eq_ignore_ascii_case("enabled=yes")) { return false; }
    match std::fs::read_to_string(dir.join("user.rules")) { Ok(r) => !HOMES.iter().all(|h| r.lines().any(|l| l.starts_with("### tuple ### allow tcp 8787:8789 0.0.0.0/0 any ") && l.contains(h))), Err(_) => !marked }
}
/// ¿El cortafuegos impide que entre el teléfono? El de Mac viene apagado y, si se enciende, pregunta él mismo.
fn walled() -> bool {
    if cfg!(windows) { !quiet("netsh").args(["advfirewall", "firewall", "show", "rule", "name=404 Hz telefono"]).output().is_ok_and(|o| o.status.success()) }
    else if cfg!(target_os = "linux") { ufw_walled(&std::env::var_os("HZ404_UFW").map_or_else(|| "/etc/ufw".into(), PathBuf::from), allowed_file().exists()) } else { false }
}
fn quiet(name: &str) -> std::process::Command {
    #[allow(unused_mut)] let mut c = std::process::Command::new(name); #[cfg(windows)] std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); c
}
/// Lo que se ejecuta como administrador en Windows. Quita también los bloqueos que deja pulsar «Cancelar» en su aviso.
fn windows_script(me: &str) -> String {
    format!("$ErrorActionPreference='Stop'; Get-NetFirewallApplicationFilter -Program '{}' -ErrorAction SilentlyContinue | Get-NetFirewallRule | Where-Object {{ $_.Direction -eq 'Inbound' -and $_.Action -eq 'Block' }} | Remove-NetFirewallRule; Get-NetFirewallRule -DisplayName '404 Hz telefono' -ErrorAction SilentlyContinue | Remove-NetFirewallRule; New-NetFirewallRule -DisplayName '404 Hz telefono' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 8787-8789 -RemoteAddress {} -Profile Any | Out-Null", me.replace('\'', "''"), HOMES.join(","))
}
/// Pide permiso con la ventana del sistema y lo deja puesto para siempre.
fn unwall() -> Result<(), String> {
    let mut c = if cfg!(windows) {
        let me = std::env::current_exe().map_err(|e| e.to_string())?; let mut c = quiet("powershell"); c.env("HZ404_PERMISO", windows_script(&me.to_string_lossy()));
        c.args(["-NoProfile", "-Command", "$e=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($env:HZ404_PERMISO)); try { $p=Start-Process powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile','-EncodedCommand',$e; exit $p.ExitCode } catch { exit 126 }"]); c
    } else {
        let script = HOMES.iter().map(|h| format!("ufw allow proto tcp from {h} to any port 8787:8789 comment '404 Hz'")).collect::<Vec<_>>().join(" && "); let mut c = quiet("pkexec"); c.args(["/bin/sh", "-c", &script]); c
    };
    let o = c.stdin(std::process::Stdio::null()).output().map_err(|_| "Este sistema no puede pedir el permiso desde 404 Hz.".to_string())?;
    match o.status.code() { Some(0) => { let _ = std::fs::write(allowed_file(), ""); Ok(()) } Some(126) => Err("No se dio el permiso. Puedes intentarlo de nuevo.".into()), Some(127) => Err("No se pudo pedir la contraseña o no era correcta.".into()), _ => Err("El cortafuegos no aceptó el cambio.".into()) }
}
#[derive(Default)]
struct Wall { on: bool, busy: bool, why: String }
enum Msg { Cmd(Vec<Value>), Hello, Gone }
struct Hub { token: String, stop: AtomicBool, conns: AtomicUsize, last: Mutex<HashMap<&'static str, String>>, clients: Mutex<Vec<SyncSender<String>>> }
pub struct Phone { yt: String, wall: Arc<Mutex<Wall>>, hub: Arc<Hub>, port: u16, rx: Receiver<Msg>, pub url: String, qr: Option<(usize, Vec<bool>)>, checked: Instant, sent: Instant, lib: (Option<(u64, usize)>, Instant), held: HashSet<String>, touched: [bool; 2], pub n: usize }

fn lan() -> Vec<Ipv4Addr> {
    let home = |i: &Ipv4Addr| !(i.octets()[0] == 192 && i.octets()[1] == 168 || i.octets()[0] == 10);
    let mut v: Vec<Ipv4Addr> = if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|i| !i.is_loopback() && !["docker", "br-", "veth", "virbr", "tun", "tap", "tailscale", "wg"].iter().any(|p| i.name.starts_with(p))).filter_map(|i| match i.ip() { std::net::IpAddr::V4(a) if !a.is_link_local() => Some(a), _ => None }).collect(); v.sort_by_key(home); v
}
fn hexed(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }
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
    pub fn key() -> Result<String, String> { let mut k = [0u8; 12]; getrandom::fill(&mut k).map_err(|e| e.to_string())?; Ok(hexed(&k)) }
    pub fn start(token: String, wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let l = PORTS.map(|p| TcpListener::bind(("0.0.0.0", p))).find(|l| l.is_ok()).unwrap_or_else(|| TcpListener::bind(("0.0.0.0", 0))).map_err(|e| e.to_string())?; let port = l.local_addr().map_err(|e| e.to_string())?.port();
        let hub = Arc::new(Hub { token, stop: AtomicBool::new(false), conns: AtomicUsize::new(0), last: Default::default(), clients: Default::default() }); let (tx, rx) = std::sync::mpsc::channel(); let (h, wake) = (hub.clone(), Arc::new(wake));
        std::thread::spawn(move || for s in l.incoming() {
            if h.stop.load(Relaxed) { break; } let Ok(s) = s else { std::thread::sleep(Duration::from_millis(50)); continue }; if h.conns.load(Relaxed) >= 48 { continue; }
            h.conns.fetch_add(1, Relaxed); let (h, tx, wake) = (h.clone(), tx.clone(), wake.clone()); std::thread::spawn(move || { serve(&h, s, &tx, &*wake); h.conns.fetch_sub(1, Relaxed); });
        });
        let old = Instant::now().checked_sub(Duration::from_secs(9)).unwrap_or_else(Instant::now); let mut p = Self { yt: String::new(), wall: Default::default(), hub, port, rx, url: String::new(), qr: None, checked: old, sent: old, lib: (None, old), held: HashSet::new(), touched: [false; 2], n: 0 }; p.address(); if cfg!(windows) { let w = p.wall.clone(); std::thread::spawn(move || { let on = walled(); w.lock().unwrap().on = on; }); } Ok(p)
    }
    /// Dirección y código QR; se rehacen si cambia la red.
    fn address(&mut self) { self.checked = Instant::now(); if cfg!(target_os = "linux") { self.wall.lock().unwrap().on = walled(); } let url = lan().first().map(|i| format!("http://{i}:{}/?k={}", self.port, self.hub.token)).unwrap_or_default(); if url != self.url { self.qr = qrcode::QrCode::new(&url).ok().filter(|_| !url.is_empty()).map(|q| (q.width(), q.to_colors().iter().map(|c| *c == qrcode::Color::Dark).collect())); self.url = url; } }
    fn push(&self, t: &'static str, d: String) { let m = event(t, &d); if t != "msg" { self.hub.last.lock().unwrap().insert(t, d); } self.hub.clients.lock().unwrap().retain(|c| c.try_send(m.clone()).is_ok()); }
}
impl Drop for Phone { fn drop(&mut self) { self.hub.stop.store(true, Relaxed); self.hub.clients.lock().unwrap().clear(); let _ = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_millis(300)); } }

impl App {
    fn phone_free(&mut self, p: &mut Phone) { for d in 0..2 { if std::mem::take(&mut p.touched[d]) { self.jog_touch(d, false); } } for id in std::mem::take(&mut p.held) { self.press(&id, false); } }
    pub fn phone_on(&mut self, ctx: &egui::Context) {
        let k = &self.store.phone_key; if k.len() != 24 || !k.bytes().all(|b| b.is_ascii_hexdigit()) { match Phone::key() { Ok(k) => self.store.phone_key = k, Err(e) => { self.status = format!("No se pudo activar el teléfono: {e}"); return; } } }
        let c = ctx.clone(); match Phone::start(self.store.phone_key.clone(), move || c.request_repaint()) { Ok(p) => { self.x.phone = Some(p); self.store.phone_on = true; self.touch(); } Err(e) => self.status = format!("No se pudo activar el teléfono: {e}") }
    }
    pub fn phone_off(&mut self) { self.store.phone_on = false; self.touch(); self.phone_stop(); }
    fn phone_stop(&mut self) { if let Some(mut p) = self.x.phone.take() { self.phone_free(&mut p); } }
    /// Código nuevo: los teléfonos que tenían el anterior dejan de entrar.
    fn phone_renew(&mut self, ctx: &egui::Context) { self.phone_stop(); self.store.phone_key.clear(); self.phone_on(ctx); }
    /// Lo que el teléfono ve de YouTube: solo lo que se puede cargar desde ahí.
    fn phone_youtube(&self) -> String {
        let rows: Vec<Value> = self.x.yt.rows.iter().filter_map(|v| { let own = self.youtube_track(v).is_some(); (own || v.free).then(|| json!({ "id": v.id, "title": v.title, "artist": v.channel, "dur": v.dur, "own": own, "part": self.x.yt.jobs.get(&v.id).map(|j| (j.part() * 100.0) as u32) })) }).collect();
        let note = if self.x.yt.busy { "Buscando…" } else if !self.x.yt.rows.is_empty() && rows.is_empty() { "Nada con licencia Creative Commons. Prueba con otras palabras." } else if rows.is_empty() { &self.x.yt.note } else { "" }; json!({ "note": note, "rows": rows }).to_string()
    }
    pub fn phone_tick(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.x.phone.take() else { return }; let ids = |m: &Value| m["id"].as_str().unwrap_or("").to_string();
        while let Ok(m) = p.rx.try_recv() { match m {
            Msg::Hello => { p.n += 1; self.status = "Teléfono conectado".into(); } Msg::Gone => { p.n = p.n.saturating_sub(1); self.phone_free(&mut p); self.status = "Teléfono desconectado".into(); } // corte de wifi: suelta todo
            Msg::Cmd(l) => for m in l { let d = match m["n"].as_str() { Some("A") => Some(0), Some("B") => Some(1), _ => None }; let v = m["v"].as_f64().filter(|v| v.is_finite()); match (m["t"].as_str().unwrap_or(""), d, v) {
                ("set", _, Some(v)) => self.set_ctl(&ids(&m), v as f32), ("down", ..) => { let id = ids(&m); self.press(&id, true); p.held.insert(id); } ("up", ..) => { let id = ids(&m); if p.held.remove(&id) { self.press(&id, false); } }
                ("touch", Some(d), Some(v)) => { p.touched[d] = v != 0.0; self.jog_touch(d, v != 0.0); } ("jog", Some(d), Some(v)) => self.jog_turn(d, v.clamp(-2.0, 2.0), false),
                ("load", Some(d), _) => if let Some(t) = self.known(Path::new(&ids(&m))) { if self.playing(d) { p.push("msg", json!(format!("El plato {} está sonando: páusalo antes de cargar", ["A", "B"][d])).to_string()); } else { self.load(d, t); } },
                ("yt", ..) => if let Some(q) = m["q"].as_str().filter(|q| q.len() <= 500) { self.x.yt.query = q.to_string(); self.youtube_search(ctx); }
                ("ytload", Some(d), _) => { let id = ids(&m); if self.playing(d) { p.push("msg", json!(format!("El plato {} está sonando: páusalo antes de cargar", ["A", "B"][d])).to_string()); } else if let Some(v) = self.x.yt.rows.iter().find(|v| v.id == id).cloned() && (v.free || self.youtube_track(&v).is_some()) { let t = self.youtube_payload(&v); self.load(d, t); } }
                _ => {} } }
        } }
        if p.checked.elapsed() > Duration::from_secs(3) { p.address(); }
        if p.n > 0 {
            if p.sent.elapsed() >= Duration::from_millis(95) { p.sent = Instant::now(); p.push("state", self.phone_state().to_string()); let y = self.phone_youtube(); if y != p.yt { p.push("yt", y.clone()); p.yt = y; } }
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
        let (url, n) = (p.url.clone(), p.n); let (mut off, mut renew) = (false, false); ui.horizontal_top(|ui| {
            if let Some((w, m)) = &p.qr { let (q, _) = ui.allocate_exact_size(vec2(250.0, 250.0), Sense::hover()); ui.painter().rect_filled(q, 6.0, Color32::WHITE); let k = (250.0 / (*w as f32 + 8.0)).floor(); let o = q.center() - egui::Vec2::splat(k * *w as f32 / 2.0); for (i, _) in m.iter().enumerate().filter(|x| *x.1) { ui.painter().rect_filled(r(o.x + (i % w) as f32 * k, o.y + (i / w) as f32 * k, k, k), 0.0, Color32::BLACK); } }
            ui.add_space(10.0); ui.vertical(|ui| {
                let mut w = p.wall.lock().unwrap(); if w.on && n == 0 {
                    ui.colored_label(pal().hot, if cfg!(windows) { "Windows puede bloquear la entrada del teléfono." } else { "El cortafuegos de este equipo no deja entrar al teléfono." }); ui.add_space(4.0);
                    if ui.add_enabled(!w.busy, egui::Button::new(egui::RichText::new(if w.busy { "Esperando tu permiso…" } else { "Permitir teléfono" }).strong()).min_size(vec2(210.0, 34.0))).clicked() {
                        w.busy = true; w.why.clear(); let (a, c) = (p.wall.clone(), ui.ctx().clone()); std::thread::spawn(move || { let r = unwall(); let on = walled(); let mut w = a.lock().unwrap(); w.busy = false; match r { Ok(()) => w.on = on, Err(e) => w.why = e } drop(w); c.request_repaint(); });
                    }
                    if w.why.is_empty() { ui.weak("Se hace una sola vez y vale para cualquier wifi. Internet sigue sin poder entrar."); } else { ui.colored_label(pal().hot, &w.why); } ui.add_space(10.0);
                } let blocked = w.on; drop(w);
                if url.is_empty() { ui.colored_label(pal().hot, "Este equipo no está conectado a ninguna red. Conéctalo y el código aparecerá aquí."); } else { ui.label("1. Conecta el teléfono al mismo wifi que este equipo."); ui.label("2. Abre la cámara y apunta al código."); ui.add_space(8.0); if ui.button("Copiar enlace").clicked() { ui.ctx().copy_text(url.clone()); self.status = "Enlace copiado".into(); } }
                ui.add_space(8.0); ui.colored_label(if n > 0 { pal().col[1] } else { pal().hot }, match n { 0 => "Esperando al teléfono…".into(), 1 => "1 teléfono conectado".into(), n => format!("{n} teléfonos conectados") }); ui.add_space(8.0); ui.horizontal(|ui| { off = ui.button("Desactivar").clicked(); renew = ui.button("Cambiar código").on_hover_text("Los teléfonos que ya entraron tendrán que escanear el nuevo").clicked(); }); ui.add_space(8.0);
                ui.weak("Tu teléfono queda recordado y vuelve a entrar solo. Quien tenga el código puede manejar tu música: cámbialo para echar a los demás."); if !url.is_empty() && n == 0 && !blocked { ui.weak(format!("Si el teléfono no abre la página, permite el puerto {} en el cortafuegos.", self.x.phone.as_ref().map_or(0, |p| p.port))); }
            }); }); if off { self.phone_off(); } if renew { let c = ui.ctx().clone(); self.phone_renew(&c); }
    }
}

#[cfg(test)]
mod wall_tests {
    use super::*;
    #[test]
    fn reconoce_el_permiso() {
        let d = std::env::temp_dir().join(format!("404hz-ufw-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let put = |f: &str, t: &str| std::fs::write(d.join(f), t).unwrap();
        assert!(!ufw_walled(&d, false)); put("ufw.conf", "ENABLED=no\n"); assert!(!ufw_walled(&d, false)); put("ufw.conf", "# x\nENABLED=yes\n"); assert!(ufw_walled(&d, false));
        let all: String = HOMES.iter().map(|h| format!("### tuple ### allow tcp 8787:8789 0.0.0.0/0 any {h} in comment=343034\n")).collect(); assert!(!ufw_walled(&d, true)); put("user.rules", &all); assert!(!ufw_walled(&d, false));
        put("user.rules", all.lines().next().unwrap()); assert!(ufw_walled(&d, false)); std::fs::remove_dir_all(d).unwrap(); assert!(windows_script("C:\\O'Brien\\a.exe").contains("'C:\\O''Brien\\a.exe'"));
    }
}
