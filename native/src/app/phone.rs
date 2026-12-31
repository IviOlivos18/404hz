//! Mando desde el teléfono: servidor en la red local que solo existe mientras está activado. La clave se guarda para que tu teléfono vuelva a entrar solo; «Cambiar código» echa a todos.
use super::*;
use serde_json::{Value, json};
use std::{collections::HashSet, io::{BufRead, BufReader, Read, Write}, net::{Ipv4Addr, TcpListener, TcpStream}, sync::{Mutex, atomic::{AtomicBool, AtomicUsize}, mpsc::{Receiver, Sender, SyncSender, sync_channel}}};
const PAGE: &str = include_str!("../../assets/mando.html");
const FONTS: [&[u8]; 2] = [include_bytes!("../../assets/JetBrainsMono-Regular.ttf"), include_bytes!("../../assets/JetBrainsMono-Bold.ttf")];
const LIMIT: u64 = 16384;
/// Carpetas que el teléfono puede recorrer: las que ya salen en la biblioteca, sin el disco entero ni nada oculto.
fn inside(p: &Path, roots: &[PathBuf]) -> Option<PathBuf> { let p = p.canonicalize().ok()?; roots.iter().filter_map(|r| r.canonicalize().ok()).any(|r| p.strip_prefix(&r).is_ok_and(|x| !x.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')))).then_some(p) }
fn b64(b: &[u8]) -> String { const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; let mut o = String::with_capacity(b.len() * 4 / 3 + 4); for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..4 { o.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); } } o }
/// Onda de una canción a unas 90 columnas por segundo: el teléfono la dibuja y la mueve él solo.
fn wave_event(w: Option<&hz404_core::analysis::Wave>, sr: f64) -> String {
    let Some(w) = w else { return json!({ "n": 0 }).to_string() }; let hop = hz404_core::analysis::HOP as f64; let step = ((sr / hop / 90.0).round() as usize).max(1); let cut = |v: &[u8]| b64(&v.chunks(step).map(|c| *c.iter().max().unwrap()).collect::<Vec<_>>());
    json!({ "n": w.lo.len().div_ceil(step), "cps": sr / hop / step as f64, "lo": cut(&w.lo), "mi": cut(&w.mi), "hi": cut(&w.hi) }).to_string()
}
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
enum Msg { Cmd(Vec<Value>), Hello, Gone, Loose }
struct Hub { token: String, stop: AtomicBool, conns: AtomicUsize, last: Mutex<HashMap<&'static str, String>>, clients: Mutex<Vec<SyncSender<String>>> }
pub struct Phone { /// Onda enviada de cada plato, y respuestas que se preparan aparte para no frenar la ventana.
    ips: Vec<(Ipv4Addr, &'static str)>, /// Enseñar el código aunque ya haya un teléfono.
    more: bool, /// La que eligió el usuario si el equipo está en varias redes.
    ip: Option<Ipv4Addr>, waves: [usize; 3], late: (Sender<(&'static str, Value)>, Receiver<(&'static str, Value)>), net: Option<bool>, yt: String, /// Cola de Automix ya enviada.
    queue: (Option<Vec<PathBuf>>, u64, Instant), wall: Arc<Mutex<Wall>>, hub: Arc<Hub>, port: u16, rx: Receiver<Msg>, pub url: String, qr: Option<(usize, Vec<bool>)>, checked: Instant, sent: Instant, lib: (Option<(u64, usize, usize)>, Instant), book: (Option<(u64, usize, usize)>, Arc<Vec<Track>>), shelf: Arc<Mutex<(PathBuf, Vec<PathBuf>, Arc<Vec<Track>>)>>, held: HashSet<String>, touched: [bool; 2], pub n: usize }

/// ¿Es wifi? El teléfono siempre entra por ahí, también cuando es él quien da la zona wifi.
fn wireless(name: &str) -> bool { if cfg!(target_os = "linux") { Path::new("/sys/class/net").join(name).join("wireless").exists() } else { let n = name.to_lowercase(); ["wi-fi", "wifi", "wlan", "wireless", "inal"].iter().any(|x| n.contains(x)) } }
/// Orden de las redes: la zona de un teléfono (iPhone, Android o su cable USB), el wifi, el cable y lo demás.
fn rank(wifi: bool, a: Ipv4Addr) -> u8 { match a.octets() { [172, 20, 10, _] | [192, 168, 42 | 43, _] => 0, [192, 168, ..] | [10, ..] => 2 - wifi as u8, _ => 4 - wifi as u8 } }
/// Direcciones de este equipo, con la difusión de cada red.
fn nets() -> Vec<(Ipv4Addr, Option<Ipv4Addr>, &'static str)> {
    let mut v: Vec<(u8, Ipv4Addr, Option<Ipv4Addr>, &'static str)> = if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|i| !i.is_loopback() && !["docker", "br-", "veth", "virbr", "tun", "tap", "tailscale", "wg"].iter().any(|p| i.name.starts_with(p))).filter_map(|i| match &i.addr { if_addrs::IfAddr::V4(a) if !a.ip.is_link_local() => { let wifi = wireless(&i.name); let k = rank(wifi, a.ip); Some((k, a.ip, a.broadcast, if k == 0 { "Zona del teléfono" } else if wifi { "Wifi" } else { "Cable" })) }, _ => None }).collect(); v.sort_by_key(|x| x.0); v.into_iter().map(|x| (x.1, x.2, x.3)).collect()
}
/// Una dirección por red, con su nombre: si el cable y el wifi van a la misma casa, da igual cuál.
fn lan() -> Vec<(Ipv4Addr, &'static str)> { let mut v: Vec<(Ipv4Addr, &'static str)> = vec![]; for (ip, _, n) in nets() { if !v.iter().any(|x| x.0.octets()[..3] == ip.octets()[..3]) { v.push((ip, n)); } } v }
/// Puertas de enlace: cuando el teléfono da la zona wifi, la puerta es él.
#[cfg(target_os = "linux")]
fn gates() -> Vec<Ipv4Addr> { let mut v: Vec<Ipv4Addr> = std::fs::read_to_string("/proc/net/route").unwrap_or_default().lines().skip(1).filter_map(|l| { let g = u32::from_str_radix(l.split_whitespace().nth(2)?, 16).ok()?; (g != 0).then(|| Ipv4Addr::from(g.to_le_bytes())) }).filter(|g| g.is_private()).collect(); v.sort(); v.dedup(); v }
#[cfg(not(target_os = "linux"))]
fn gates() -> Vec<Ipv4Addr> { vec![] }
/// Puerto donde el teléfono escucha el anuncio.
const CALL: u16 = 8786;
fn hmac(key: &[u8], text: &[u8]) -> Vec<u8> { use sha2::{Digest, Sha256}; let mut k = [0u8; 64]; if key.len() > 64 { k[..32].copy_from_slice(&Sha256::digest(key)); } else { k[..key.len()].copy_from_slice(key); } let part = |x: u8, t: &[u8]| Sha256::new().chain_update(k.map(|b| b ^ x)).chain_update(t).finalize().to_vec(); part(0x5c, &part(0x36, text)) }
/// «Aquí estoy»: dirección y puerto firmados con la clave, que no viaja. Quien no la tenga no puede hacerse pasar por este equipo.
fn beacon(token: &str, ip: Ipv4Addr, port: u16) -> String { let t = format!("404HZ1 {ip} {port}"); let m = hexed(&hmac(token.as_bytes(), t.as_bytes())); format!("{t} {m}") }
fn call_out(hub: &Hub, port: u16) {
    let mut n = 0u32; while !hub.stop.load(Relaxed) {
        if n % 3 == 0 || hub.clients.lock().unwrap().is_empty() { let gates = gates(); for (ip, all, _) in nets() { let Ok(s) = std::net::UdpSocket::bind((ip, 0)) else { continue }; let _ = s.set_broadcast(true); let b = beacon(&hub.token, ip, port); for to in all.into_iter().chain(gates.iter().copied()) { let _ = s.send_to(b.as_bytes(), (to, CALL)); } } }
        n = n.wrapping_add(1); std::thread::sleep(Duration::from_secs(1));
    }
}
/// Solo para el saludo de WebSocket, que lo exige.
fn sha1(m: &[u8]) -> [u8; 20] {
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0]; let mut d = m.to_vec(); d.push(0x80); while d.len() % 64 != 56 { d.push(0); } d.extend((m.len() as u64 * 8).to_be_bytes());
    for b in d.chunks(64) { let mut w = [0u32; 80]; for (i, c) in b.chunks(4).enumerate() { w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]); } for i in 16..80 { w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1); }
        let [mut a, mut b, mut c, mut e, mut f] = h; for (i, w) in w.iter().enumerate() { let (x, k) = match i / 20 { 0 => (b & c | !b & e, 0x5a827999), 1 => (b ^ c ^ e, 0x6ed9eba1), 2 => (b & c | b & e | c & e, 0x8f1bbcdc), _ => (b ^ c ^ e, 0xca62c1d6u32) }; let t = a.rotate_left(5).wrapping_add(x).wrapping_add(f).wrapping_add(k).wrapping_add(*w); f = e; e = c; c = b.rotate_left(30); b = a; a = t; }
        for (h, x) in h.iter_mut().zip([a, b, c, e, f]) { *h = h.wrapping_add(x); } }
    let mut o = [0; 20]; for (o, h) in o.chunks_mut(4).zip(h) { o.copy_from_slice(&h.to_be_bytes()); } o
}
fn shake(key: &str) -> String { b64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes())) }
/// Un mensaje de texto entero del navegador; nada si se cierra o no es lo esperado.
fn frame(r: &mut impl Read) -> Option<Vec<u8>> {
    let mut h = [0; 2]; r.read_exact(&mut h).ok()?; if h[0] != 0x81 || h[1] & 0x80 == 0 { return None; }
    let n = match h[1] & 0x7f { 126 => { let mut b = [0; 2]; r.read_exact(&mut b).ok()?; u16::from_be_bytes(b) as u64 } 127 => return None, n => n as u64 }; if n > LIMIT { return None; }
    let mut k = [0; 4]; r.read_exact(&mut k).ok()?; let mut b = vec![0; n as usize]; r.read_exact(&mut b).ok()?; for (i, b) in b.iter_mut().enumerate() { *b ^= k[i % 4]; } Some(b)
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
        let mut left = LIMIT; let first = line(&mut r, &mut left)?; let mut w = first.split(' '); let (verb, target) = (w.next()?, w.next()?); let mut len = 0u64; let mut hi = String::new();
        loop { let h = line(&mut r, &mut left)?; if h.is_empty() { break; } if let Some((k, v)) = h.split_once(':') && k.eq_ignore_ascii_case("content-length") { len = v.trim().parse().ok()?; } else if let Some((k, v)) = h.split_once(':') && k.eq_ignore_ascii_case("sec-websocket-key") { hi = v.trim().into(); } }
        let (path, query) = target.split_once('?').unwrap_or((target, "")); let key = query.split('&').find_map(|p| p.strip_prefix("k=")).unwrap_or("");
        if !same(key, &hub.token) { answer(&mut s, "403 Forbidden", "text/plain", "Escanea de nuevo el código QR de 404 Hz."); return None; }
        if len > LIMIT { answer(&mut s, "413 Content Too Large", "text/plain", ""); return None; } let mut body = vec![0; len as usize]; r.read_exact(&mut body).ok()?;
        let fine = match (verb, path) {
            ("GET", "/letra") => { let f = FONTS[query.contains("b=1") as usize]; write!(s, "HTTP/1.1 200 OK\r\nContent-Type: font/ttf\r\nContent-Length: {}\r\nCache-Control: private, max-age=604800\r\n\r\n", f.len()).is_ok() && s.write_all(f).is_ok() }
            ("GET", "/") => answer(&mut s, "200 OK", "text/html", PAGE),
            ("POST", "/cmd") => match serde_json::from_slice::<Vec<Value>>(&body) { Ok(mut l) => { l.truncate(200); tx.send(Msg::Cmd(l)).ok()?; wake(); s.write_all(b"HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\n\r\n").is_ok() } Err(_) => answer(&mut s, "400 Bad Request", "text/plain", "") },
            // Canal directo para los movimientos: no esperan respuesta, así que no se suma la ida y vuelta de la red.
            ("GET", "/ws") if !hi.is_empty() => {
                write!(s, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", shake(&hi)).ok()?;
                // El teléfono da señal cada segundo: si calla, se perdió el wifi y se suelta lo que tuviera cogido.
                s.set_read_timeout(Some(Duration::from_millis(3500))).ok()?;
                while !hub.stop.load(Relaxed) { let Some(mut l) = frame(&mut r).and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()) else { break }; if l.is_empty() { continue; } l.truncate(200); tx.send(Msg::Cmd(l)).ok()?; wake(); }
                let _ = tx.send(Msg::Loose); wake(); return None;
            }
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
        let h = hub.clone(); std::thread::spawn(move || call_out(&h, port));
        let old = Instant::now().checked_sub(Duration::from_secs(9)).unwrap_or_else(Instant::now); let mut p = Self { ips: vec![], more: false, ip: None, waves: [usize::MAX; 3], late: std::sync::mpsc::channel(), net: None, yt: String::new(), queue: (None, 0, old), wall: Default::default(), hub, port, rx, url: String::new(), qr: None, checked: old, sent: old, lib: (None, old), book: Default::default(), shelf: Default::default(), held: HashSet::new(), touched: [false; 2], n: 0 }; p.address(); if cfg!(windows) { let w = p.wall.clone(); std::thread::spawn(move || { let on = walled(); w.lock().unwrap().on = on; }); } Ok(p)
    }
    /// Dirección y código QR; se rehacen si cambia la red.
    fn address(&mut self) { self.checked = Instant::now(); if cfg!(target_os = "linux") { self.wall.lock().unwrap().on = walled(); } self.ips = lan(); let ip = self.ip.filter(|i| self.ips.iter().any(|x| x.0 == *i)).or(self.ips.first().map(|x| x.0)); let url = ip.map(|i| format!("http://{i}:{}/?k={}", self.port, self.hub.token)).unwrap_or_default(); if url != self.url { self.qr = qrcode::QrCode::new(&url).ok().filter(|_| !url.is_empty()).map(|q| (q.width(), q.to_colors().iter().map(|c| *c == qrcode::Color::Dark).collect())); self.url = url; } }
    fn push(&self, t: &'static str, d: String) { let m = event(t, &d); if t != "msg" && t != "list" { self.hub.last.lock().unwrap().insert(t, d); } self.hub.clients.lock().unwrap().retain(|c| c.try_send(m.clone()).is_ok()); }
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
    fn phone_youtube(&self, net: Option<bool>) -> String {
        let rows: Vec<Value> = self.x.yt.rows.iter().map(|v| { let own = self.youtube_have(&v.id); json!({ "id": v.id, "title": v.title, "artist": v.channel, "dur": v.dur, "own": own, "part": self.x.yt.jobs.get(&v.id).map(|j| (j.part() * 100.0) as u32) }) }).collect();
        let note = if self.x.yt.busy { "Buscando…" } else if rows.is_empty() { &self.x.yt.note } else if !self.x.yt.more_note.is_empty() { &self.x.yt.more_note } else { "" };
        json!({ "note": note, "rows": rows, "net": net, "busy": self.x.yt.busy, "more": self.x.yt.more, "more_busy": self.x.yt.more_busy }).to_string()
    }
    /// Carpetas de arriba del todo: fijadas, propias y las del equipo.
    fn phone_roots(&self) -> Vec<(String, PathBuf)> { let mut v: Vec<(String, PathBuf)> = vec![]; let named = |p: &PathBuf| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p.clone()); for (n, p) in self.store.pins.iter().chain(&self.store.roots).filter(|p| !self.gone(p)).map(named).chain(self.roots.iter().cloned()) { if p.parent().is_some() && !v.iter().any(|x| x.1 == p) { v.push((n, p)); } } v }
    /// Una página de canciones para el teléfono: `*` es toda la música, vacío las carpetas de arriba y lo demás una carpeta. Se prepara en otro hilo.
    fn phone_list(&self, p: &mut Phone, m: &Value, ctx: &egui::Context) {
        let at = m["id"].as_str().unwrap_or("").to_string(); let q = m["q"].as_str().unwrap_or("").chars().take(200).collect::<String>(); let from = m["from"].as_u64().unwrap_or(0) as usize; let many = m["many"].as_u64().unwrap_or(80).clamp(1, 400) as usize; let k = m["k"].clone(); /* Toda la carpeta a Automix. */ let every = m["every"] == true; let roots = self.phone_roots();
        if at.is_empty() { p.push("list", json!({ "k": k, "at": "", "from": 0, "total": 0, "dirs": roots.iter().map(|(n, p)| json!([n, p.to_string_lossy()])).collect::<Vec<_>>(), "songs": [] }).to_string()); return; }
        let all = at == "*"; let sig = self.phone_sig(); if all && p.book.0 != Some(sig) { let mut seen = HashSet::new(); let mut l: Vec<Track> = self.store.tracks.values().chain(&self.files).filter(|t| !t.bad && !self.gone(&t.path) && seen.insert(&t.path)).cloned().collect(); l.sort_by_cached_key(|t| t.title.to_lowercase()); p.book = (Some(sig), Arc::new(l)); }
        let known: HashMap<PathBuf, Track> = if all { HashMap::new() } else { self.store.tracks.iter().filter(|(p, _)| p.parent().is_some_and(|d| d == Path::new(&at))).map(|(p, t)| (p.clone(), t.clone())).collect() }; let (tx, c, book, shelf) = (p.late.0.clone(), ctx.clone(), p.book.1.clone(), p.shelf.clone());
        std::thread::spawn(move || {
            let l: Vec<PathBuf> = roots.into_iter().map(|r| r.1).collect(); let mut dirs = vec![]; let songs = if all { book } else {
                if inside(Path::new(&at), &l).is_none() { let _ = tx.send(("list", json!({ "k": k, "at": at, "from": 0, "total": 0, "dirs": [], "songs": [], "bad": true }))); c.request_repaint(); return; }
                // La carpeta abierta se recuerda: pedir la página siguiente no vuelve a leer el disco.
                let mut s = shelf.lock().unwrap(); if from == 0 && q.is_empty() || s.0 != Path::new(&at) { let (d, f) = library::list(Path::new(&at)); *s = (PathBuf::from(&at), d, Arc::new(f)); }
                if from == 0 { let f = q.to_lowercase(); dirs = s.1.iter().map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p)).filter(|(n, _)| n.to_lowercase().contains(&f)).take(1000).map(|(n, p)| json!([n, p.to_string_lossy()])).collect(); } s.2.clone() };
            let hit: Vec<&Track> = songs.iter().filter(|t| q.trim().is_empty() || library::matches(known.get(&t.path).unwrap_or(t), &q)).collect(); if every { let l: Vec<&Track> = hit.iter().filter(|t| !t.bad).map(|t| known.get(&t.path).unwrap_or(t)).collect(); let _ = tx.send(("qall", json!(l))); c.request_repaint(); return; } let page: Vec<Value> = hit.iter().skip(from).take(many).map(|t| known.get(&t.path).unwrap_or(t)).map(|t| json!({ "id": t.path.to_string_lossy(), "title": t.title, "artist": t.artist, "bpm": t.bpm, "key": t.key })).collect();
            let _ = tx.send(("list", json!({ "k": k, "at": at, "from": from, "total": hit.len(), "dirs": dirs, "songs": page }))); c.request_repaint();
        });
    }
    /// Una canción pedida por el teléfono: de la biblioteca o de una carpeta que puede ver.
    fn phone_song(&self, id: &str) -> Option<Track> { self.known(Path::new(id)).or_else(|| { let l: Vec<PathBuf> = self.phone_roots().into_iter().map(|r| r.1).collect(); let q = PathBuf::from(id); (library::is_audio(&q) && q.is_file() && inside(&q, &l).is_some()).then(|| library::track(&q)) }) }
    fn phone_sig(&self) -> (u64, usize, usize) { (self.x.heard + (self.x.moved << 32), self.files.len(), self.store.tracks.len()) }
    /// Un aviso corto en el teléfono, si hay alguno.
    pub fn phone_say(&self, t: &str) { if let Some(p) = &self.x.phone { p.push("msg", json!(t).to_string()); } }
    /// ¿Hay internet en la computadora? Solo hace falta para YouTube.
    fn phone_net(&self, p: &Phone, ctx: &egui::Context) { let (tx, c) = (p.late.0.clone(), ctx.clone()); std::thread::spawn(move || { let _ = tx.send(("net", json!(crate::youtube::online()))); c.request_repaint(); }); }
    pub fn phone_tick(&mut self, ctx: &egui::Context) {
        let mut fresh = false; let Some(mut p) = self.x.phone.take() else { return }; let ids = |m: &Value| m["id"].as_str().unwrap_or("").to_string();
        while let Ok(m) = p.rx.try_recv() { match m {
            Msg::Hello => { p.n += 1; self.status = "Teléfono conectado".into(); } Msg::Loose => self.phone_free(&mut p), Msg::Gone => { p.n = p.n.saturating_sub(1); self.phone_free(&mut p); self.status = "Teléfono desconectado".into(); } // corte de wifi: suelta todo
            Msg::Cmd(l) => for m in l { if !matches!(m["t"].as_str(), Some("jog" | "set")) { fresh = true; } let d = match m["n"].as_str() { Some("A") => Some(0), Some("B") => Some(1), _ => None }; let v = m["v"].as_f64().filter(|v| v.is_finite()); match (m["t"].as_str().unwrap_or(""), d, v) {
                ("set", _, Some(v)) => self.set_ctl(&ids(&m), v as f32), ("down", ..) => { let id = ids(&m); self.press(&id, true); p.held.insert(id); } ("up", ..) => { let id = ids(&m); if p.held.remove(&id) { self.press(&id, false); } }
                ("touch", Some(d), Some(v)) => { p.touched[d] = v != 0.0; self.jog_touch(d, v != 0.0); } ("jog", Some(d), Some(v)) => self.jog_turn(d, v.clamp(-2.0, 2.0), false),
                ("list", ..) => self.phone_list(&mut p, &m, ctx), ("net", ..) => { p.net = None; self.phone_net(&p, ctx); }
                ("load", Some(d), _) => if let Some(t) = self.phone_song(&ids(&m)) { if self.playing(d) { p.push("msg", json!(format!("El plato {} está sonando: páusalo antes de cargar", ["A", "B"][d])).to_string()); } else { self.load(d, t); } },
                ("yt", ..) => if let Some(q) = m["q"].as_str().filter(|q| q.len() <= 500) { self.phone_net(&p, ctx); self.x.yt.query = q.to_string(); self.youtube_search(ctx); }
                // Automix: la cola es la misma que se ve en la computadora. Lo que diga la app se enseña también en el teléfono.
                (k @ ("auto" | "mixnow" | "qadd" | "qyt" | "qtop" | "qup" | "qdel" | "qsort" | "qshuffle" | "qclear"), ..) => {
                    let id = ids(&m); let path = PathBuf::from(&id); let i = self.store.queue.iter().position(|q| *q == path); let mut say = true;
                    match (k, i) {
                        ("auto", _) => self.automix(v.is_some_and(|v| v != 0.0)), ("mixnow", _) => self.mix_now(), ("qadd", _) => if let Some(t) = self.phone_song(&id) { self.enqueue(vec![t]); },
                        ("qyt", _) => if let Some(v) = self.x.yt.rows.iter().find(|v| v.id == id).cloned() { let t = self.youtube_payload(&v); if !self.youtube_drop(&t, To::Side(true)) { self.enqueue(vec![t]); } },
                        _ => { say = false; match (k, i) { ("qtop", Some(i)) => { let q = self.store.queue.remove(i); self.store.queue.insert(0, q); } ("qup", Some(i)) if i > 0 => self.store.queue.swap(i - 1, i), ("qdel", Some(i)) => { self.store.queue.remove(i); } ("qsort", _) => self.sort_queue(), ("qshuffle", _) => self.shuffle_queue(), ("qclear", _) => self.store.queue.clear(), _ => {} } if self.x.auto.on { self.x.auto.queue = true; } self.touch(); }
                    }
                    if say && !(k == "auto" && self.x.auto.on) && !self.status.is_empty() { p.push("msg", json!(self.status).to_string()); }
                }
                ("ytmore", ..) => self.youtube_more(ctx),
                ("ytload", Some(d), _) => { let id = ids(&m); if self.playing(d) { p.push("msg", json!(format!("El plato {} está sonando: páusalo antes de cargar", ["A", "B"][d])).to_string()); } else if let Some(v) = self.x.yt.rows.iter().find(|v| v.id == id).cloned() { let t = self.youtube_payload(&v); self.load(d, t); } }
                _ => {} } }
        } }
        if p.checked.elapsed() > Duration::from_secs(3) { p.address(); }
        while let Ok((t, v)) = p.late.1.try_recv() { if t == "net" { p.net = v.as_bool(); } else if t == "qall" { if let Ok(l) = serde_json::from_value::<Vec<Track>>(v) && !l.is_empty() { self.enqueue(l); p.push("msg", json!(self.status).to_string()); } } else { p.push(t, v.to_string()); } }
        if p.n > 0 {
            for d in 0..2 { let k = &self.decks[d]; let w = k.wave.as_ref().filter(|_| k.track.is_some()); let id = w.map_or(0, |_| k.seen); if p.waves[d] != id { p.waves[d] = id; p.push(["waveA", "waveB"][d], wave_event(w.map(|w| &**w), self.sr)); fresh = true; } }
            // La que entra en el mismo plato: su onda viaja una vez, antes de hacer falta.
            let w = self.x.solo.one.as_ref().filter(|o| o.plan.is_some()).and_then(|o| Some((o.k.wave.as_ref()?, o.k.seen))); let id = w.map_or(0, |w| w.1); if p.waves[2] != id { p.waves[2] = id; p.push("waveN", wave_event(w.map(|w| &**w.0), self.sr)); }
            /* Un botón se refleja enseguida; lo demás, diez veces por segundo. */ if fresh || p.sent.elapsed() >= Duration::from_millis(95) { p.sent = Instant::now(); p.push("state", self.phone_state().to_string()); let y = self.phone_youtube(p.net); if y != p.yt { p.push("yt", y.clone()); p.yt = y; } }
            // La cola solo viaja cuando cambia, y de una larga basta el principio.
            if p.queue.0.as_ref() != Some(&self.store.queue) || p.queue.1 != self.x.heard && p.queue.2.elapsed() > Duration::from_secs(2) {
                let rows: Vec<Value> = self.store.queue.iter().take(200).map(|q| { let t = self.store.tracks.get(q); json!({ "id": q.to_string_lossy(), "title": t.map_or_else(|| q.file_stem().unwrap_or_default().to_string_lossy().into_owned(), |t| t.title.clone()), "artist": t.map_or("", |t| &t.artist), "bpm": t.map_or(0.0, |t| t.bpm), "key": t.map_or("", |t| &t.key) }) }).collect();
                p.push("queue", json!({ "total": self.store.queue.len(), "rows": rows }).to_string()); p.queue = (Some(self.store.queue.clone()), self.x.heard, Instant::now());
            }
            // Solo un aviso de que hay cambios; las canciones se piden por páginas.
            let sig = self.phone_sig(); if p.lib.0 != Some(sig) && p.lib.1.elapsed() > Duration::from_secs(2) { p.lib = (Some(sig), Instant::now()); p.push("lib", json!(sig.2).to_string()); }
            ctx.request_repaint_after(Duration::from_millis(100));
        } self.x.phone = Some(p);
    }
    /// Lo que falta para que suene la canción pedida.
    fn phone_wait(&self, d: usize) -> String { if let Some(j) = self.x.yt.jobs.values().find(|j| matches!(j.to, To::Deck(k, _) if k == d)) { return format!("Bajando {:.0} %", j.part() * 100.0); } if self.decks[d].loading { "Cargando…".into() } else { String::new() } }
    fn phone_state(&self) -> Value {
        let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()); let skin = [pal().bg, pal().panel, pal().well, pal().line, pal().ink, pal().dim, pal().hot].map(hex); let mut on = vec![]; let mut v = serde_json::Map::new(); let mut decks = serde_json::Map::new();
        for (d, n) in ["A", "B"].iter().enumerate() {
            for k in ["play", "cue", "sync", "pfl", "tempo0", "fx", "loop1", "loop4", "loop8", "hc1", "hc2", "hc3", "hc4", "hc5", "hc6", "hc7", "hc8"] { let id = format!("{n}.{k}"); if self.lit(&id) { on.push(id); } }
            for k in ["high", "mid", "low", "filter", "vol"] { let id = format!("{n}.{k}"); v.insert(id.clone(), json!(self.ctl(&id))); } v.insert(format!("{n}.pitch"), json!(self.pitch_now(d)));
            let t = self.decks[d].track.as_ref(); decks.insert(n.to_string(), json!({ "title": t.map_or("", |t| &t.title), "artist": t.map_or("", |t| &t.artist), "bpm": t.map_or(0.0, |t| t.bpm * self.sh.deck[d].rate.get()), "pos": if t.is_some() { self.pos(d) / self.sr } else { 0.0 }, "dur": if t.is_some() { self.decks[d].n / self.sr } else { 0.0 },
                "rate": self.sh.deck[d].v.get(), "tempo": (self.sh.deck[d].rate.get() - 1.0) * 100.0, "first": t.map_or(0.0, |t| t.first), "beat": t.map_or(0.0, |t| if t.bpm > 0.0 { 60.0 / t.bpm } else { 0.0 }), "key": t.map_or("", |t| &t.key), "level": (self.sh.deck[d].level.get().clamp(0.0, 1.0) * 50.0).round() / 50.0, "tones": self.tones(d).map(hex), "cue": t.map(|_| self.decks[d].cue / self.sr), "cues": t.map_or(vec![], |t| t.cues.iter().enumerate().filter_map(|(i, c)| c.map(|c| json!([c, hex(CUES[i])]))).collect()), "wait": self.phone_wait(d), "loop": ({ let live = self.sh.deck[d].loop_s.get() >= 0.0; [json!(if live { self.decks[d].lp.unwrap_or(self.x.loop_size[d]) } else { self.x.loop_size[d] }), json!(live), json!(self.sh.deck[d].loop_s.get() / self.sr), json!(self.sh.deck[d].loop_e.get() / self.sr)] }) }));
        } for k in ["xfader", "sampvol"] { v.insert(k.into(), json!(self.ctl(k))); }
        json!({ "d": decks, "ui": skin, "wide": WIDE, "style": self.store.wave % 3, "bank": self.bank_name(), "auto": self.x.auto.on, "mixing": self.mixing(), "next": self.x.solo.one.as_ref().and_then(|o| Some((o, o.plan?))).map(|(o, b)| json!({ "n": (["A", "B"][o.d]), "at": b.at / self.sr, "len": b.len / self.sr, "start": b.start / self.sr, "k": b.k, "title": o.k.track.as_ref().map(|t| &t.title) })), "col": { "A": hex(pal().col[0]), "B": hex(pal().col[1]) }, "pads": (0..8).map(|i| self.pad_name(i)).collect::<Vec<_>>(), "v": v, "on": on })
    }
    pub fn phone_tab(&mut self, ui: &mut Ui) {
        let step = |ui: &mut Ui, n: &str, t: &str| { ui.horizontal_top(|ui| { let (q, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover()); ui.painter().circle_filled(q.center(), 12.0, mix(pal().panel, pal().col[0], 0.25)); ui.painter().text(q.center(), Align2::CENTER_CENTER, n, egui::FontId::proportional(13.0), pal().col[0]); ui.add_space(4.0); ui.vertical(|ui| { ui.add_space(3.0); ui.label(t); }); }); ui.add_space(6.0); };
        let Some(p) = &mut self.x.phone else {
            if ui.add_sized([210.0, 34.0], egui::Button::new(egui::RichText::new("Activar en el teléfono").strong())).clicked() { let c = ui.ctx().clone(); self.phone_on(&c); } ui.add_space(6.0); ui.weak("Nadie puede conectarse mientras esté desactivado."); ui.add_space(18.0);
            step(ui, "1", "Actívalo aquí y aparecerá un código."); step(ui, "2", "Usa el mismo wifi en los dos, o conecta este equipo a la zona wifi del teléfono."); step(ui, "3", "Escanea el código desde la app 404 Hz. Solo hace falta la primera vez."); return
        };
        let (url, n) = (p.url.clone(), p.n); if n == 0 { p.more = false; } let shown = n == 0 || p.more; let (mut off, mut renew, mut chosen, mut said) = (false, false, None, None); let blocked = p.wall.lock().unwrap().on && n == 0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(250.0); let (q, _) = ui.allocate_exact_size(vec2(250.0, 250.0), Sense::hover());
                if shown && let Some((w, m)) = &p.qr { ui.painter().rect_filled(q, 10.0, Color32::WHITE); let k = (250.0 / (*w as f32 + 8.0)).floor(); let o = q.center() - egui::Vec2::splat(k * *w as f32 / 2.0); for (i, _) in m.iter().enumerate().filter(|x| *x.1) { ui.painter().rect_filled(r(o.x + (i % w) as f32 * k, o.y + (i / w) as f32 * k, k, k), 0.0, Color32::BLACK); } }
                else {
                    let k = if n > 0 { pal().col[1] } else { pal().dim }; ui.painter().rect_filled(q, 10.0, pal().well); let b = Rect::from_center_size(q.center() - vec2(0.0, 22.0), vec2(54.0, 92.0)); ui.painter().rect_stroke(b, 9.0, Stroke::new(3.0, k), egui::StrokeKind::Inside);
                    if n > 0 { let c = b.center(); ui.painter().add(egui::Shape::line(vec![c + vec2(-11.0, 0.0), c + vec2(-3.0, 9.0), c + vec2(12.0, -9.0)], Stroke::new(4.0, k))); } ui.painter().text(q.center_bottom() - vec2(0.0, 44.0), Align2::CENTER_CENTER, if n > 0 { "Conectado" } else { "Sin red" }, egui::FontId::proportional(15.0), k);
                }
                ui.add_space(8.0); if !shown { if ui.add_sized([250.0, 30.0], egui::Button::new("Añadir otro teléfono")).clicked() { p.more = true; } }
                else if !url.is_empty() && ui.add_sized([250.0, 30.0], egui::Button::new("Copiar enlace")).on_hover_text("Para abrirlo sin cámara").clicked() { ui.ctx().copy_text(url.clone()); said = Some("Enlace copiado"); }
            });
            ui.add_space(14.0); ui.vertical(|ui| {
                let (k, head, body) = if n > 0 { (pal().col[1], if n == 1 { "Teléfono conectado".to_string() } else { format!("{n} teléfonos conectados") }, "Ya puedes mezclar desde el teléfono.") } else if url.is_empty() { (pal().hot, "Sin red".into(), "Conecta este equipo a un wifi, o a la zona wifi del teléfono, y el código aparecerá solo.") } else if blocked { (pal().hot, "Falta un permiso".into(), "El cortafuegos de este equipo no deja entrar al teléfono.") } else { (pal().hot, "Esperando al teléfono…".into(), "Si ya lo usaste antes, abre la app: entra sola.") };
                egui::Frame::new().fill(pal().well).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| { ui.set_width(ui.available_width()); ui.horizontal(|ui| { let (q, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover()); ui.painter().circle_filled(q.center(), 5.0, k); ui.label(egui::RichText::new(head).strong().size(15.0)); }); ui.weak(body);
                    if blocked { let mut w = p.wall.lock().unwrap(); ui.add_space(6.0);
                        if ui.add_enabled(!w.busy, egui::Button::new(egui::RichText::new(if w.busy { "Esperando tu permiso…" } else { "Permitir teléfono" }).strong()).min_size(vec2(210.0, 34.0))).clicked() {
                            w.busy = true; w.why.clear(); let (a, c) = (p.wall.clone(), ui.ctx().clone()); std::thread::spawn(move || { let r = unwall(); let on = walled(); let mut w = a.lock().unwrap(); w.busy = false; match r { Ok(()) => w.on = on, Err(e) => w.why = e } drop(w); c.request_repaint(); });
                        }
                        if w.why.is_empty() { ui.weak("Se hace una sola vez y vale para cualquier wifi. Internet sigue sin poder entrar."); } else { ui.colored_label(pal().hot, &w.why); }
                    }
                }); ui.add_space(12.0);
                if shown && !url.is_empty() {
                    step(ui, "1", "Usa el mismo wifi en los dos, o conecta este equipo a la zona wifi del teléfono."); step(ui, "2", "Escanea el código desde la app 404 Hz. Solo hace falta la primera vez.");
                    if p.ips.len() > 1 { ui.add_space(2.0); ui.weak("¿Por dónde llega el teléfono?"); ui.horizontal_wrapped(|ui| for (i, name) in &p.ips { let twin = p.ips.iter().filter(|x| x.1 == *name).count() > 1; if ui.selectable_label(url.contains(&format!("//{i}:")), if twin { format!("{name} {i}") } else { name.to_string() }).on_hover_text(i.to_string()).clicked() { chosen = Some(*i); } }); ui.add_space(8.0); }
                }
                ui.horizontal(|ui| { off = ui.button("Desactivar").clicked(); renew = ui.button("Cambiar código").on_hover_text("Los teléfonos que ya entraron tendrán que escanear el nuevo").clicked(); }); ui.add_space(8.0);
                ui.weak("Quien tenga el código puede manejar tu música. Cámbialo para echar a los demás.");
            });
        });
        if let Some(i) = chosen { p.ip = Some(i); p.address(); } if let Some(t) = said { self.status = t.into(); } if off { self.phone_off(); } if renew { let c = ui.ctx().clone(); self.phone_renew(&c); }
    }
}

#[cfg(test)]
mod wall_tests {
    use super::*;
    #[test]
    fn el_telefono_no_sale_de_sus_carpetas() {
        let d = std::env::temp_dir().join(format!("404hz-dir-{}", std::process::id())); for x in ["musica/rock", "musica/.oculta", "fuera"] { std::fs::create_dir_all(d.join(x)).unwrap(); } let l = [d.join("musica")];
        assert!(inside(&d.join("musica"), &l).is_some() && inside(&d.join("musica/rock"), &l).is_some()); for x in ["fuera", "musica/../fuera", "musica/.oculta", "", "no-existe"] { assert!(inside(&d.join(x), &l).is_none(), "{x}"); }
        #[cfg(unix)] { std::os::unix::fs::symlink(d.join("fuera"), d.join("musica/atajo")).unwrap(); assert!(inside(&d.join("musica/atajo"), &l).is_none()); } std::fs::remove_dir_all(d).unwrap(); assert_eq!([b64(b"404"), b64(b"40"), b64(b"4")], ["NDA0", "NDA=", "NA=="]);
    }
    #[test]
    fn se_anuncia_y_abre_el_canal() {
        assert_eq!(hexed(&hmac(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"); assert_eq!(shake("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        let ip = Ipv4Addr::new(192, 168, 43, 7); let b = beacon("clave", ip, 8787); assert!(b.starts_with("404HZ1 192.168.43.7 8787 ") && b.len() == 25 + 64 && b != beacon("otra", ip, 8787), "{b}");
        let mut m = vec![0x81, 0x82, 1, 2, 3, 4]; m.extend([b'[' ^ 1, b']' ^ 2]); assert_eq!(frame(&mut &m[..]).unwrap(), b"[]"); assert!(frame(&mut &[0x88u8, 0x80, 0, 0, 0, 0][..]).is_none() && frame(&mut &[0x81u8, 0xfe, 0xff, 0xff, 0, 0, 0, 0][..]).is_none());
        let a = |a, b, c| Ipv4Addr::new(a, b, c, 5); assert!(rank(true, a(192, 168, 43)) < rank(true, a(192, 168, 1)) && rank(true, a(10, 9, 8)) < rank(false, a(192, 168, 1)) && rank(false, a(192, 168, 1)) < rank(true, a(172, 17, 0)));
    }
    #[test]
    fn reconoce_el_permiso() {
        let d = std::env::temp_dir().join(format!("404hz-ufw-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let put = |f: &str, t: &str| std::fs::write(d.join(f), t).unwrap();
        assert!(!ufw_walled(&d, false)); put("ufw.conf", "ENABLED=no\n"); assert!(!ufw_walled(&d, false)); put("ufw.conf", "# x\nENABLED=yes\n"); assert!(ufw_walled(&d, false));
        let all: String = HOMES.iter().map(|h| format!("### tuple ### allow tcp 8787:8789 0.0.0.0/0 any {h} in comment=343034\n")).collect(); assert!(!ufw_walled(&d, true)); put("user.rules", &all); assert!(!ufw_walled(&d, false));
        put("user.rules", all.lines().next().unwrap()); assert!(ufw_walled(&d, false)); std::fs::remove_dir_all(d).unwrap(); assert!(windows_script("C:\\O'Brien\\a.exe").contains("'C:\\O''Brien\\a.exe'"));
    }
}
