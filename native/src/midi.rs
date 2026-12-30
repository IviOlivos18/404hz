//! Controladores MIDI: perfiles por modelo, aprendizaje, jogs relativos, faders de 14 bits y luces.
//! Clave de un control: (estado, dato), nota 9x o CC Bx. Destinos: ids de la mesa, más A.jog, A.bend, A.touch, A.load y browse.
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, sync::{Arc, mpsc::{Receiver, Sender, channel}}, time::{Duration, Instant}};

pub type Map = HashMap<String, String>;
fn key(s: u8, n: u8) -> String { format!("{s:02X}:{n:02X}") }
fn unkey(k: &str) -> (u8, u8) { (u8::from_str_radix(&k[..2], 16).unwrap_or(0), u8::from_str_radix(&k[3..], 16).unwrap_or(0)) }
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own { pub map: Map, pub inv: Vec<String>, pub enc: HashMap<String, i32>, pub ticks: Option<f64>, /// Botones Vinyl y Mode, y Loops o Efectos en cada plato, tal como se dejaron.
    pub vinyl: bool, pub mode: bool, pub fx: [bool; 2] }
#[derive(Clone, Debug, PartialEq)]
pub enum Ev { Set(String, f32), Down(String), Up(String), Browse(i32), Touch(usize, bool), Load(usize), Jog(usize, f64, bool), Vinyl(usize, f64, bool), Act(usize, String, i32), Learned(String), Starts, Status(String), Saved, Here(String), Gone(String), /// Sin perfil ni mapa: hay que enseñarle.
    New(String) }
#[derive(Default)]
struct Dev { name: String, map: Map, inv: HashSet<String>, enc: Option<i32>, uenc: HashMap<String, i32>, ticks: f64, studio: bool, hi: HashMap<String, u8>, lsb: HashSet<String>, auto: HashMap<String, Vec<u8>>, taken: HashMap<String, (f32, f32)>, lit: HashMap<String, u8>, vinyl: bool, mode: bool, fx: [bool; 2],
    /// Último control recibido, partes altas que esperan su byte fino, mandos avisados y canal por el que habla la Studio 2A.
    prev: String, due: HashSet<String>, told: HashSet<String>, chan: u8 }
/// Aprendizaje: `id` es el control de pantalla que espera un mando.
#[derive(Default)]
pub struct Learn { pub id: Option<String>, pub wizard: bool, used: HashSet<String>, seen: HashMap<String, Vec<u8>>, last: String, dev: usize }
struct Link { port: String, full: String, _in: MidiInputConnection<()>, out: Option<MidiOutputConnection>, /// Veces que se ha intentado abrir la salida de las luces.
    tries: u8 }
pub struct Midi { devs: Vec<Dev>, links: Vec<Link>, tx: Sender<(String, Vec<u8>)>, rx: Receiver<(String, Vec<u8>)>, pub saved: HashMap<String, Own>, pub learn: Option<Learn>, scanned: Option<Instant>, lit: Instant, wake: Arc<dyn Fn() + Send + Sync>, pub error: Option<String> }

fn pioneer(full: bool) -> Map {
    let mut m = Map::new(); let mut p = |k: String, v: String| { m.insert(k, v); };
    for (k, v) in [("B6:1F", "xfader"), ("B6:17", "A.filter"), ("B6:18", "B.filter"), ("B6:0C", "cuemix")] { p(k.into(), v.into()); } if full { for (k, v) in [("B6:40", "browse"), ("96:46", "A.load"), ("96:47", "B.load")] { p(k.into(), v.into()); } }
    for (c, d) in ["A", "B"].iter().enumerate() {
        for (n, v) in [("0B", "play"), ("0C", "cue"), ("58", "sync"), ("54", "pfl"), ("36", "touch")] { p(format!("9{c}:{n}"), format!("{d}.{v}")); }
        for (n, v) in [("22", "jog"), ("23", "jog"), ("21", "bend"), ("00", "pitch"), ("13", "vol"), ("04", "gain"), ("07", "high"), ("0B", "mid"), ("0F", "low")] { p(format!("B{c}:{n}"), format!("{d}.{v}")); }
        let pad = if c == 1 { "99" } else { "97" }; for i in 0..8 { p(format!("{pad}:{i:02X}"), format!("{d}.hc{}", i + 1)); } if full {
            for (n, v) in [("10", "in"), ("11", "out"), ("4D", "reloop"), ("51", "half"), ("53", "double")] { p(format!("9{c}:{n}"), format!("{d}.{v}")); }
            // Los otros modos de los pads: loops, saltos y sampler.
            for i in 0..8 { p(format!("{pad}:{:02X}", 0x60 + i), format!("{d}.loop{}", 0.25 * f64::powi(2.0, i))); p(format!("{pad}:{:02X}", 0x20 + i), format!("{d}.jump{}{}", if i % 2 == 0 { "-" } else { "+" }, 1 << (i / 2))); p(format!("{pad}:{:02X}", 0x30 + i), format!("pad{}", i + 1)); }
        }
    } m
}
fn hercules(mids: bool) -> Map {
    let mut m = Map::from([("B0:00".to_string(), "xfader".to_string()), ("B0:01".into(), "browse".into())]);
    for (c, d) in ["A", "B"].iter().enumerate() {
        for (n, v) in [("07", "play"), ("06", "cue"), ("05", "sync"), ("0C", "pfl"), ("0D", "load"), ("08", "touch")] { m.insert(format!("9{}:{n}", c + 1), format!("{d}.{v}")); }
        for (n, v) in [("0A", "jog"), ("09", "bend"), ("00", "vol"), ("05", "gain"), ("08", "pitch"), ("02", "low"), ("04", "high"), ("01", "filter")] { m.insert(format!("B{}:{n}", c + 1), format!("{d}.{v}")); }
        if mids { m.insert(format!("B{}:03", c + 1), format!("{d}.mid")); } else { m.insert(format!("9{}:09", c + 1), format!("{d}.loop4")); } for i in 0..if mids { 8 } else { 4 } { m.insert(format!("9{}:{i:02X}", c + 6), format!("{d}.hc{}", i + 1)); }
        for (n, v) in [("09", "half"), ("0A", "double")] { m.insert(format!("9{}:{n}", c + 4), format!("{d}.{v}")); } if mids { m.insert(format!("9{}:09", c + 1), format!("{d}.in")); } m.insert(format!("9{}:0A", c + 1), format!("{d}.{}", if mids { "out" } else { "reloop" }));
        let mut pad = |n: i32, v: String| { m.insert(format!("9{}:{n:02X}", c + 6), v); }; let count = if mids { 8 } else { 4 }; for i in 0..count { pad(0x10 + i, format!("{d}.roll{}", if mids { 0.125 } else { 1.0 } * f64::powi(2.0, i))); pad(0x30 + i, format!("pad{}", i + 1 + if mids { 0 } else { c as i32 * 4 })); if mids { pad(0x70 + i, format!("{d}.jump{}{}", if i % 2 == 0 { "-" } else { "+" }, 1 << (i / 2))); } }
        for (i, v) in ["fx", "fx2", "fx3"].iter().enumerate() { pad(if mids { 0x50 } else { 0x20 } + i as i32, format!("{d}.{v}")); }
    } m
}
/// Behringer CMD Studio 2A: canal 4, plato B desplazado 0x30. Los destinos con «:» son acciones con estado.
fn studio2a() -> Map {
    let mut m = Map::new(); for (k, v) in [("B3:20", "xfader"), ("B3:21", "cuevol"), ("B3:2F", "master"), ("93:22", "*:vinyl"), ("93:23", "*:mode"), ("93:24", "*:up"), ("93:25", "*:down"), ("93:26", "*:tab"), ("93:27", "*:down")] { m.insert(k.into(), v.into()); }
    for (i, d) in ["A", "B"].iter().enumerate() { let o = i as u8 * 0x30;
        for (n, v) in [(0x01, ".cue"), (0x02, ".play"), (0x04, ":sync"), (0x06, ":bendDown"), (0x07, ":bendUp"), (0x08, ":loops"), (0x09, ":effects"), (0x16, ".pfl"), (0x17, ".load"), (0x0a, ":b1"), (0x0b, ":b2"), (0x0c, ":b3"), (0x0d, ":b4")] { m.insert(key(0x93, n + o), format!("{d}{v}")); }
        for (k, n) in [0x0e, 0x0f, 0x11, 0x12].iter().enumerate() { m.insert(key(0x93, n + o), format!("pad{}", k + 1)); }
        for (n, v) in [(0x03, ".jog"), (0x05, ":knob"), (0x13, ".high"), (0x14, ".mid"), (0x15, ".low"), (0x18, ".vol")] { m.insert(key(0xb3, n + o), format!("{d}{v}")); }
    } m
}
struct Profile { map: Map, enc: Option<i32>, ticks: f64, inv: &'static [&'static str], studio: bool }
fn profile(name: &str) -> Option<Profile> {
    let n = name.to_lowercase().replace([' ', '-', '_'], ""); let pi = |full, ticks| Profile { map: pioneer(full), enc: Some(64), ticks, inv: &[], studio: false }; let he = |mids| Profile { map: hercules(mids), enc: Some(2), ticks: 248.0, inv: &["A.pitch", "B.pitch"], studio: false };
    Some(if n.contains("studio2a") { Profile { map: studio2a(), enc: Some(64), ticks: 128.0, inv: &[], studio: true } } else if n.contains("ddj400") || n.contains("ddjflx4") { pi(true, 720.0) } else if n.contains("ddj200") { pi(false, 128.0) } else if n.contains("inpulse200") { he(false) } else if n.contains("inpulse300") { he(true) } else { return None })
}
/// Relativo: 64 = centro en 64; 2 = complemento a dos (1 adelante, 127 atrás).
fn guess(l: &[u8]) -> i32 { if l.iter().all(|x| (*x as i32 - 64).abs() < 32) { 64 } else { 2 } }
fn rel(enc: i32, v: u8) -> i32 { let v = v as i32; if enc == 64 { v - 64 } else if v > 63 { v - 128 } else { v } }
fn deck(id: &str) -> Option<usize> { match id.as_bytes().first() { Some(b'A') => Some(0), Some(b'B') => Some(1), _ => None } }
/// Los mandos continuos; el resto son botones.
pub fn is_range(id: &str) -> bool { !id.starts_with('=') && (matches!(id, "xfader" | "master" | "cuemix" | "cuevol" | "sampvol") || id.split_once('.').is_some_and(|(_, p)| matches!(p, "vol" | "gain" | "pitch" | "low" | "mid" | "high" | "filter" | "fxamt"))) }
/// Nombre sin el « (2)» que distingue a dos aparatos iguales.
pub fn model(n: &str) -> &str { n.strip_suffix(')').and_then(|s| s.rsplit_once(" (")).filter(|(_, k)| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())).map_or(n, |x| x.0) }
/// Cliente ALSA de «Studio 2A:Studio 2A MIDI 1 20:0»: el mismo número es el mismo aparato.
fn client(full: &str) -> Option<&str> { let (c, p) = full.rsplit(' ').next()?.split_once(':')?; (!c.is_empty() && !p.is_empty() && (c.to_owned() + p).bytes().all(|b| b.is_ascii_digit())).then_some(c) }
/// Dos aparatos iguales no comparten nombre; los puertos de un mismo aparato, sí.
fn call(base: &str, full: &str, used: &[(String, String)]) -> String {
    if let Some(c) = client(full) && let Some(u) = used.iter().find(|u| model(&u.0) == base && client(&u.1) == Some(c)) { return u.0.clone(); }
    if !used.iter().any(|u| u.0 == base) { return base.into(); } (2..).map(|i| format!("{base} ({i})")).find(|n| !used.iter().any(|u| u.0 == *n)).unwrap()
}
fn said(id: &str) -> String { let (d, k) = id.split_once('.').unwrap_or(("", id)); let n = match k { "xfader" => "Crossfader", "master" => "Master", "cuemix" => "Mezcla de audífonos", "cuevol" => "Audífonos", "sampvol" => "Sampler", "vol" => "Volumen", "gain" => "Ganancia", "pitch" => "Tempo", "low" => "Graves", "mid" => "Medios", "high" => "Agudos", "filter" => "Filtro", _ => "Efecto" }; if d.is_empty() { n.into() } else { format!("{n} {d}") } }

impl Dev {
    fn new(name: String, own: Option<&Own>) -> Self { let mut d = Self { name, ticks: 300.0, chan: 3, ..Default::default() }; d.refresh(own); d }
    fn refresh(&mut self, own: Option<&Own>) {
        self.map.clear(); self.inv.clear(); self.uenc.clear(); self.enc = None; self.ticks = 300.0;
        if let Some(p) = profile(&self.name) { self.map = p.map; self.enc = p.enc; self.ticks = p.ticks; self.studio = p.studio; self.inv = p.inv.iter().map(|s| s.to_string()).collect(); }
        (self.vinyl, self.mode, self.fx) = own.map_or_else(Default::default, |o| (o.vinyl, o.mode, o.fx));
        if let Some(o) = own { self.map.extend(o.map.clone()); self.inv.extend(o.inv.iter().cloned()); self.uenc = o.enc.clone(); if let Some(t) = o.ticks { self.ticks = t; } }
    }
    fn encoding(&mut self, k: &str, v: u8) -> i32 { if let Some(e) = self.uenc.get(k).copied().or(self.enc) { return e; } let l = self.auto.entry(k.into()).or_default(); if l.len() < 12 { l.push(v); } guess(l) }
    /// Toma suave: si la pantalla cambió el valor, el mando no actúa hasta alcanzarlo.
    fn absolute(&mut self, k: &str, id: &str, mut v: f32, get: &dyn Fn(&str) -> Option<f32>, ev: &mut Vec<Ev>) {
        // Lo ya movido en esta misma tanda todavía no está en pantalla.
        let Some(now) = ev.iter().rev().find_map(|e| match e { Ev::Set(i, x) if i == id => Some(*x), _ => None }).or_else(|| get(id)) else { return }; if self.inv.contains(id) { v = 1.0 - v; }
        // La primera vez no se sabe dónde estaba el mando: si algo suena, tampoco salta.
        if !self.taken.contains_key(k) && get("!live").is_some_and(|x| x > 0.5) { self.taken.insert(k.into(), (f32::INFINITY, v)); }
        if let Some((set, raw)) = self.taken.get_mut(k) && (now - *set).abs() > 0.02 && (v - now).abs() > 0.05 && (*raw - now) * (v - now) > 0.0 { *raw = v; if self.told.insert(k.into()) { ev.push(Ev::Status(format!("{}: lleva el mando hasta el {:.0} % para tomarlo", said(id), if self.inv.contains(id) { 1.0 - now } else { now } * 100.0))); } return; }
        self.told.remove(k); ev.push(Ev::Set(id.into(), v)); self.taken.insert(k.into(), (v, v));
    }
    fn message(&mut self, m: &[u8], get: &dyn Fn(&str) -> Option<f32>, ev: &mut Vec<Ev>) {
        let (mut s, n, v) = (m[0], m.get(1).copied().unwrap_or(0), m.get(2).copied().unwrap_or(0)); let ty = s & 0xf0;
        // La Studio 2A sale de fábrica en otro canal: se le entiende en cualquiera y las luces van por el mismo.
        if self.studio { let hi = if ty == 0x80 { 0x90 } else { ty }; let c = s & 15; if self.map.contains_key(&key(hi | 3, n)) && (c == 3 || !self.map.contains_key(&key(hi | c, n))) { if self.chan != c { self.chan = c; self.lit.clear(); } s = ty | 3; } }
        if ty == 0xe0 { let k = key(s, 0); if let Some(id) = self.map.get(&k).cloned() { self.absolute(&k, &id, (v as f32 * 128.0 + n as f32) / 16383.0, get, ev); } return; }
        let cc = ty == 0xb0; let k = key(if cc { s } else { 0x90 | (s & 15) }, n); let down = if cc { v > 63 } else { ty == 0x90 && v > 0 }; let before = std::mem::replace(&mut self.prev, k.clone());
        let Some(id) = self.map.get(&k).cloned() else {
            // Byte fino de un control de 14 bits: solo si viene justo detrás de su parte alta, o si ese mando ya demostró que lo usa.
            if cc && (32..64).contains(&n) { let h = key(s, n - 32); if let (Some(id), Some(hi)) = (self.map.get(&h).cloned(), self.hi.get(&h).copied()) && is_range(&id) && (before == h || self.lsb.contains(&h)) { self.lsb.insert(h.clone()); self.due.remove(&h); self.absolute(&h, &id, (hi as f32 * 128.0 + v as f32) / 16383.0, get, ev); } } return;
        };
        if id.starts_with('=') { ev.push(if down { Ev::Down(id) } else { Ev::Up(id) }); return; }
        if let Some((who, what)) = id.split_once(':') {
            let x = if cc { rel(self.encoding(&k, v), v).signum() } else { down as i32 };
            if who == "*" { match what { "vinyl" if down => { self.vinyl = !self.vinyl; ev.push(Ev::Status(if self.vinyl { "Vinyl activado: el jog hace scratch" } else { "Vinyl desactivado: el jog empuja un poquito la canción" }.into())); } "mode" if down => { self.mode = !self.mode; ev.push(Ev::Status(format!("Los mandos Pitch ahora {}", if self.mode { "cambian el tempo" } else { "recorren la biblioteca" }))); } "up" if down => ev.push(Ev::Browse(-1)), "down" if down => ev.push(Ev::Browse(1)), "tab" if down => ev.push(Ev::Act(0, "tab".into(), 1)), _ => {} } return; }
            let Some(d) = deck(who) else { return }; match what { "loops" | "effects" => if down { self.fx[d] = what == "effects"; }, "knob" if !self.fx[d] && !self.mode => if x != 0 { ev.push(Ev::Browse(x)); }, "b1" | "b2" | "b3" | "b4" => if down { ev.push(Ev::Act(d, format!("{}{what}", if self.fx[d] { "fx-" } else { "loop-" }), 1)); }, "knob" => ev.push(Ev::Act(d, if self.fx[d] { "fx-knob" } else { "tempo-knob" }.into(), x)), _ => ev.push(Ev::Act(d, what.into(), x)) } return;
        }
        if id == "browse" { let e = self.uenc.get(&k).copied().unwrap_or(if self.enc.is_some() { 2 } else { self.encoding(&k, v) }); let r = rel(e, v); if r != 0 { ev.push(Ev::Browse(r.signum())); } return; }
        if let (Some(d), Some((_, part))) = (deck(&id), id.split_once('.')) { match part {
            "touch" => { ev.push(Ev::Touch(d, down)); return; } "load" => { if down { ev.push(Ev::Load(d)); } return; }
            "jog" | "bend" => { let r = rel(self.encoding(&k, v), v); ev.push(if self.studio { Ev::Vinyl(d, r.signum() as f64 / self.ticks, self.vinyl) } else { Ev::Jog(d, r as f64 / self.ticks, part == "bend") }); return; } _ => {}
        } }
        if is_range(&id) { if cc { self.hi.insert(k.clone(), v);
            // Dos partes altas seguidas sin byte fino: no lo usa, y se le vuelve a hacer caso tal cual.
            if self.lsb.contains(&k) && !self.due.insert(k.clone()) { self.lsb.remove(&k); self.due.remove(&k); } if !self.lsb.contains(&k) { self.absolute(&k, &id, v as f32 / 127.0, get, ev); } } } else { ev.push(if down { Ev::Down(id) } else { Ev::Up(id) }); }
    }
    /// Las luces copian el estado de los botones en pantalla. 2 = parpadeo propio del aparato.
    fn lights(&self, on: &dyn Fn(&str) -> bool, ms: u128) -> HashMap<String, u8> {
        if self.studio { let mut l = HashMap::from([("93:22".to_string(), self.vinyl as u8), ("93:23".into(), self.mode as u8), ("93:25".into(), 1), ("93:26".into(), 1)]); for (i, d) in ["A", "B"].iter().enumerate() { let mut p = |n: u8, v: u8| { l.insert(key(0x93, n + i as u8 * 0x30), v); }; p(1, 1); p(2, if on(&format!("{d}.play")) { 1 } else { 2 }); p(0x16, on(&format!("{d}.pfl")) as u8); p(8, !self.fx[i] as u8); p(9, if self.fx[i] { (ms / if on(&format!("{d}.fx")) { 150 } else { 400 } % 2) as u8 } else { 0 }); } return l; }
        self.map.iter().filter(|(k, id)| k.starts_with('9') && !id.contains(':') && !id.ends_with(".touch") && !id.ends_with(".load")).map(|(k, id)| (k.clone(), if on(id) { 127 } else { 0 })).collect()
    }
}

impl Midi {
    pub fn new(saved: HashMap<String, Own>, wake: impl Fn() + Send + Sync + 'static) -> Self { let (tx, rx) = channel(); Self { devs: vec![], links: vec![], tx, rx, saved, learn: None, scanned: None, lit: Instant::now(), wake: Arc::new(wake), error: None } }
    pub fn names(&self) -> Vec<String> { self.devs.iter().map(|d| d.name.clone()).collect() }
    pub fn inverted(&self, id: &str) -> bool { self.devs.iter().any(|d| d.inv.contains(id)) }
    pub fn mapped(&self, id: &str) -> bool { self.devs.iter().any(|d| d.map.values().any(|v| v == id)) }
    fn refresh(&mut self) { for d in &mut self.devs { d.refresh(self.saved.get(&d.name)); } }
    fn scan(&mut self, ev: &mut Vec<Ev>) -> Result<(), String> {
        let new = || MidiInput::new("404 Hz").map_err(|e| e.to_string()); let probe = new()?; let ports: Vec<_> = probe.ports().into_iter().filter_map(|p| Some((p.id(), probe.port_name(&p).ok()?))).filter(|(_, n)| { let n = n.to_lowercase(); !n.contains("through") && !n.contains("404 hz") && !n.contains("pipewire") }).collect();
        for i in (0..self.links.len()).rev() { if !ports.iter().any(|p| p.0 == self.links[i].port) { self.links.remove(i); let n = self.devs.remove(i).name; if !self.devs.iter().any(|d| d.name == n) { ev.push(Ev::Status(format!("{n} desconectado"))); ev.push(Ev::Gone(n)); } } }
        for (id, full) in ports { if self.links.iter().any(|l| l.port == id) { continue; }
            // ALSA añade «cliente:puerto 20:0» al nombre: se queda lo estable.
            let base = full.split(':').next().unwrap_or(&full).trim().to_string(); let used: Vec<_> = self.devs.iter().zip(&self.links).map(|(d, l)| (d.name.clone(), l.full.clone())).collect(); let name = call(&base, &full, &used); let twin = used.iter().any(|u| u.0 == name); if name != base && !self.saved.contains_key(&name) && let Some(o) = self.saved.get(&base).cloned() { self.saved.insert(name.clone(), o); } let mut log = None; let inp = new()?; let Some(port) = inp.find_port_by_id(&id) else { continue }; let (tx, wake, me) = (self.tx.clone(), self.wake.clone(), id.clone());
            let c = match inp.connect(&port, "404 Hz", move |_, m, _| { let _ = tx.send((me.clone(), m.to_vec())); wake(); }, ()) { Ok(c) => c, Err(e) => { ev.push(Ev::Status(format!("{name}: {e}"))); continue; } };
            let out = lamp(&full, self.links.iter().filter(|l| l.full == full).count());
            if !twin && profile(&name).is_none() && self.saved.get(&name).is_none_or(|o| o.map.is_empty()) && let Some(o) = installed(&base) { let n = o.map.len(); self.install(&name, o); ev.push(Ev::Saved); log = Some(n); }
            let known = profile(&name).is_some() || self.saved.get(&name).is_some_and(|o| o.map.len() > 8); if !twin { if !known { ev.push(Ev::New(name.clone())); } ev.push(Ev::Status(if let Some(n) = log { format!("{name} listo: {n} mandos, con el mapa de Mixxx de esta computadora") } else if known { format!("{name} conectado, perfil listo") } else { format!("{name} conectado. Abre Configuración › Controlador y usa el asistente") })); }
            let d = Dev::new(name.clone(), self.saved.get(&name)); if !twin { if d.studio { ev.push(Ev::Starts); } ev.push(Ev::Here(name)); } self.devs.push(d); self.links.push(Link { port: id, full, _in: c, out, tries: 0 });
        }
        // Si la salida de las luces no se pudo abrir, o falló, se insiste unas cuantas veces.
        for i in 0..self.links.len() { if self.links[i].out.is_none() && self.links[i].tries < 10 { let f = self.links[i].full.clone(); let nth = self.links[..i].iter().filter(|l| l.full == f).count(); self.links[i].tries += 1; self.links[i].out = lamp(&f, nth); self.devs[i].lit.clear(); } } Ok(())
    }
    pub fn tick(&mut self, get: &dyn Fn(&str) -> Option<f32>, on: &dyn Fn(&str) -> bool, ms: u128) -> Vec<Ev> {
        let mut ev = vec![]; if self.scanned.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) { self.error = self.scan(&mut ev).err(); self.scanned = Some(Instant::now()); }
        while let Ok((port, m)) = self.rx.try_recv() { if let Some(i) = self.links.iter().position(|l| l.port == port) { self.handle(i, &m, get, &mut ev); } }
        if self.lit.elapsed() > Duration::from_millis(60) { self.lit = Instant::now(); for (d, l) in self.devs.iter_mut().zip(&mut self.links) { let Some(out) = &mut l.out else { continue }; let mut bad = false; for (k, v) in d.lights(on, ms) { if d.lit.get(&k) != Some(&v) { let (mut s, n) = unkey(&k); if d.studio && s & 15 == 3 { s = s & 0xf0 | d.chan; } if out.send(&[s, n, v]).is_err() { bad = true; break; } d.lit.insert(k, v); } } if bad { l.out = None; d.lit.clear(); } } } ev
    }
    fn handle(&mut self, i: usize, m: &[u8], get: &dyn Fn(&str) -> Option<f32>, ev: &mut Vec<Ev>) {
        let Some(&s) = m.first() else { return }; if ![0x80, 0x90, 0xb0, 0xe0].contains(&(s & 0xf0)) { return; } if self.learn.is_some() { self.teach(i, m, ev); } else {
            let d = &mut self.devs[i]; let was = (d.vinyl, d.mode, d.fx); d.message(m, get, ev);
            if was != (d.vinyl, d.mode, d.fx) { let o = self.saved.entry(d.name.clone()).or_default(); (o.vinyl, o.mode, o.fx) = (d.vinyl, d.mode, d.fx); ev.push(Ev::Saved); }
        }
    }
    fn teach(&mut self, i: usize, m: &[u8], ev: &mut Vec<Ev>) {
        let (s, n, v) = (m[0], if m[0] & 0xf0 == 0xe0 { 0 } else { m.get(1).copied().unwrap_or(0) }, m.get(2).copied().unwrap_or(0)); let (cc, bend) = (s & 0xf0 == 0xb0, s & 0xf0 == 0xe0); let k = key(if cc || bend { s } else { 0x90 | (s & 15) }, n); let down = if cc || bend { v > 63 } else { s & 0xf0 == 0x90 && v > 0 };
        let l = self.learn.as_mut().unwrap(); let Some(id) = l.id.clone() else { return }; let own = self.saved.entry(self.devs[i].name.clone()).or_default(); let fine = (cc && (32..64).contains(&n)).then(|| key(s, n - 32));
        if l.used.contains(&k) || fine.as_ref().is_some_and(|f| l.used.contains(f) || l.seen.contains_key(f) || *f == l.last) { return; } l.dev = i;
        if id.ends_with(".jog") { if cc { let x = l.seen.entry(k.clone()).or_default(); x.push(v); if !l.wizard && x.len() >= 6 { own.enc.insert(k.clone(), guess(x)); own.map.insert(k, id.clone()); Self::done(l, ev, id); } } else if down { l.used.insert(k.clone()); own.map.insert(k, id.replace("jog", "touch")); } self.refresh(); return; }
        if id == "browse" || is_range(&id) { if !cc && !bend { return; } let x = l.seen.entry(k.clone()).or_default(); x.push(v); if x.len() < 4 { return; } if id == "browse" { own.enc.insert(k.clone(), guess(x)); } else if x.iter().max().unwrap() - x.iter().min().unwrap() < 8 { return; } } else if !down { return; }
        l.used.insert(k.clone()); l.last = k.clone(); own.map.retain(|_, v| *v != id || l.wizard); own.map.insert(k, id.clone()); Self::done(l, ev, id); self.refresh();
    }
    fn done(l: &mut Learn, ev: &mut Vec<Ev>, id: String) { l.id = None; l.seen.clear(); ev.push(Ev::Saved); ev.push(Ev::Learned(id)); }
    pub fn pick(&mut self, id: &str, wizard: bool) { let l = self.learn.get_or_insert_with(Default::default); l.id = Some(id.into()); l.wizard = wizard; l.seen.clear(); }
    /// Se ha pedido una vuelta completa, así que la suma da la resolución del jog.
    pub fn end_jog(&mut self) -> bool {
        let Some(l) = &mut self.learn else { return false }; let Some(id) = l.id.clone() else { return false }; let Some((k, x)) = l.seen.iter().max_by_key(|x| x.1.len()).filter(|x| x.1.len() >= 6).map(|(k, x)| (k.clone(), x.clone())) else { return false }; let Some(d) = self.devs.get(l.dev) else { return false };
        let own = self.saved.entry(d.name.clone()).or_default(); let e = guess(&x); own.enc.insert(k.clone(), e); own.map.insert(k.clone(), id); l.used.insert(k); let t = x.iter().map(|v| rel(e, *v)).sum::<i32>().abs(); if t > 20 { own.ticks = Some(t as f64); } l.id = None; l.seen.clear(); self.refresh(); true
    }
    pub fn turned(&self) -> bool { self.learn.as_ref().is_some_and(|l| l.seen.values().any(|x| x.len() > 5)) }
    pub fn invert(&mut self, id: &str) { for d in &self.devs { let o = self.saved.entry(d.name.clone()).or_default(); if o.inv.iter().any(|x| x == id) { o.inv.retain(|x| x != id) } else { o.inv.push(id.into()) } } self.refresh(); }
    pub fn restore(&mut self, saved: HashMap<String, Own>) { self.saved = saved; self.refresh(); }
    pub fn reset(&mut self, name: &str) { self.saved.remove(name); self.refresh(); }
    /// Comandos puestos en los botones de un aparato: (botón, comando con «=»).
    pub fn commands(&self, name: &str) -> Vec<(String, String)> { let mut v: Vec<_> = self.saved.get(name).into_iter().flat_map(|o| &o.map).filter(|x| x.1.starts_with('=')).map(|(a, b)| (a.clone(), b.clone())).collect(); v.sort(); v }
    pub fn unbind(&mut self, name: &str, k: &str) { if let Some(o) = self.saved.get_mut(name) { o.map.remove(k); } self.refresh(); }
    pub fn install(&mut self, name: &str, o: Own) -> usize { let n = o.map.len(); let u = self.saved.entry(name.into()).or_default(); u.map.extend(o.map); u.enc.extend(o.enc); for i in o.inv { if !u.inv.contains(&i) { u.inv.push(i); } } if o.ticks.is_some() { u.ticks = o.ticks; } self.refresh(); n }
}

/// Salida de las luces: la de ese mismo puerto; entre dos con el nombre idéntico, la que toca por orden.
fn lamp(full: &str, nth: usize) -> Option<MidiOutputConnection> {
    let o = MidiOutput::new("404 Hz").ok()?; let l: Vec<_> = o.ports().into_iter().filter_map(|p| Some((o.port_name(&p).ok()?, p))).collect(); let base = |n: &str| n.split(':').next().unwrap_or(n).trim().to_string();
    let i = l.iter().enumerate().filter(|x| x.1.0 == full).nth(nth).or_else(|| l.iter().enumerate().find(|x| client(full).is_some() && client(&x.1.0) == client(full))).or_else(|| { let mut same = l.iter().enumerate().filter(|x| base(&x.1.0) == base(full)); let one = same.next()?; same.next().is_none().then_some(one) })?.0; o.connect(&l[i].1, "404 Hz luces").ok()
}
/// Dónde deja Mixxx sus mapas en cada sistema; primero los del usuario.
fn map_dirs() -> Vec<std::path::PathBuf> {
    if let Some(d) = std::env::var_os("HZ404_MAPAS") { return vec![d.into()]; } let mut v = vec![]; if let Some(h) = dirs::home_dir() { v.push(h.join(".mixxx/controllers")); v.push(h.join("Library/Containers/org.mixxx.mixxx/Data/Library/Application Support/Mixxx/controllers")); v.push(h.join(".var/app/org.mixxx.Mixxx/.mixxx/controllers")); } if let Some(l) = dirs::data_local_dir() { v.push(l.join("Mixxx/controllers")); }
    for p in ["/usr/share/mixxx/controllers", "/usr/local/share/mixxx/controllers", "/var/lib/flatpak/app/org.mixxx.Mixxx/current/active/files/share/mixxx/controllers", "/Applications/Mixxx.app/Contents/Resources/controllers", "C:\\Program Files\\Mixxx\\controllers"] { v.push(p.into()); } v
}
/// ¿Hablan del mismo aparato? Compara sin espacios ni adornos y devuelve cuántas letras coinciden.
fn alike(dev: &str, map: &str) -> usize {
    let flat = |s: &str| { let mut s = s.to_lowercase(); for w in ["midi 1", "midi", "scripts", "usb"] { s = s.replace(w, ""); } s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>() }; let (a, b) = (flat(dev), flat(map)); let (s, l) = if a.len() < b.len() { (&a, &b) } else { (&b, &a) };
    // Un nombre corto o sin número («Hercules», «MixTrack») sirve para demasiados modelos: solo vale si es idéntico.
    let Some(i) = l.find(s.as_str()) else { return 0 }; let number = |s: &str| s.bytes().any(|b| b.is_ascii_digit()); let cut = s.as_bytes().last().is_some_and(u8::is_ascii_digit) && l.as_bytes().get(i + s.len()).is_some_and(u8::is_ascii_alphanumeric); if s.is_empty() || a != b && (s.len() < 5 || !number(s) || cut) { 0 } else { s.len() + (a == b) as usize * 100 }
}
/// Mapa de Mixxx ya instalado en esta computadora para un controlador sin perfil propio.
fn installed(dev: &str) -> Option<Own> {
    let mut best: Vec<(usize, Own)> = vec![]; for d in map_dirs() { for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned(); let Some(stem) = n.strip_suffix(".midi.xml") else { continue }; let Ok(b) = std::fs::read(f.path()) else { continue }; let x = String::from_utf8_lossy(&b); let part = |a: &str, z: &str| x.split_once(a).and_then(|(_, r)| r.split_once(z)).map_or("", |(v, _)| v);
        let k = [stem, part("<name>", "</name>"), part("<controller id=\"", "\"")].iter().map(|s| alike(dev, s)).max().unwrap_or(0); if k > 0 && best.iter().all(|b| b.0 < k) && let Ok(o) = parse_mixxx(&x) && o.map.len() > 8 && o.map.values().any(|v| v.ends_with(".play") || v.ends_with(".vol")) { best.push((k, o)); }
    } } best.pop().map(|b| b.1)
}
/// Lee un mapa .midi.xml de Mixxx y se queda con los mandos que existen aquí.
/// Loops con tamaño, efectos, sampler y volumen general de Mixxx.
fn extra(g: &str, low: &str, l: Option<&str>, cc: bool) -> Option<String> {
    let size = |p: &str| low.strip_prefix(p).and_then(|x| x.strip_suffix("_activate").or(x.strip_suffix("_toggle"))).and_then(|x| x.parse::<f64>().ok()).filter(|x| (0.03..=64.0).contains(x));
    if let Some(l) = l && !g.contains("Rack") { if let Some(n) = size("beatlooproll_") { return Some(format!("{l}.roll{n}")); } if let Some(n) = size("beatloop_") { return Some(format!("{l}.loop{n}")); } if let Some((n, w)) = low.strip_prefix("beatjump_").and_then(|x| x.split_once('_')) && let Ok(n) = n.parse::<f64>() && (0.03..=64.0).contains(&n) && matches!(w, "forward" | "backward") { return Some(format!("{l}.jump{}{n}", if w == "forward" { "+" } else { "-" })); } }
    if g == "[Master]" && cc && matches!(low, "volume" | "gain" | "main_gain") { return Some("master".into()); }
    if let Some(n) = g.strip_prefix("[Sampler").and_then(|x| x.strip_suffix(']')).and_then(|x| x.parse::<u8>().ok()) { return ((1..9).contains(&n) && matches!(low, "cue_gotoandplay" | "start_play" | "play")).then(|| format!("pad{n}")); }
    let (u, e) = g.strip_prefix("[EffectRack1_EffectUnit")?.strip_suffix(']')?.split_once('_').map_or((g.strip_prefix("[EffectRack1_EffectUnit")?.strip_suffix(']')?, ""), |x| x); let d = match u { "1" => "A", "2" => "B", _ => return None }; match (e, low) { ("Effect1", "enabled") => Some(format!("{d}.fx")), ("Effect2", "enabled") => Some(format!("{d}.fx2")), ("Effect3", "enabled") => Some(format!("{d}.fx3")), ("", "mix") if cc => Some(format!("{d}.fxamt")), _ => None }
}
pub fn parse_mixxx(xml: &str) -> Result<Own, String> {
    let opt = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }; let doc = roxmltree::Document::parse_with_options(xml, opt).map_err(|e| format!("no es un mapa válido: {e}"))?; let mut o = Own::default(); let mut used = HashSet::new(); let mut pads: [Vec<(u8, u8)>; 2] = Default::default();
    let strip = |s: &str, l: &[&str]| l.iter().find_map(|x| s.strip_suffix(x)).unwrap_or(s).to_string();
    for c in doc.descendants().filter(|n| n.has_tag_name("control") && n.parent().is_some_and(|p| p.has_tag_name("controls"))) {
        let t = |n: &str| c.children().find(|x| x.has_tag_name(n)).and_then(|x| x.text()).unwrap_or("").trim().to_string(); let num = |s: String| s.strip_prefix("0x").or(s.strip_prefix("0X")).map_or_else(|| s.parse::<u8>().ok(), |h| u8::from_str_radix(h, 16).ok());
        let (Some(st), no, g, raw) = (num(t("status")), num(t("midino")).unwrap_or(0), t("group"), t("key")) else { continue }; let has = |n: &str| c.children().any(|x| x.has_tag_name("options") && x.children().any(|y| y.has_tag_name(n)));
        let low = raw.to_lowercase(); let path: Vec<&str> = low.split('.').collect(); let last = path[path.len() - 1]; let part = if path.len() > 1 && matches!(last, "input" | "inputmsb") { path[path.len() - 2] } else { last };
        let (base, idx) = part.strip_suffix(']').and_then(|p| p.rsplit_once('[')).map_or((part, None), |(b, i)| (b, i.parse::<usize>().ok())); let k = strip(base, &["button"]); let ty = st & 0xf0;
        if ![0x90, 0xb0, 0xe0].contains(&ty) || format!("{raw}{}", t("description")).to_lowercase().contains("shift") || has("fourteen-bit-lsb") || k.ends_with("lsb") || k.ends_with("lowvalue") { continue; }
        let d = if g.contains("[Channel1]") { Some(0) } else if g.contains("[Channel2]") { Some(1) } else { None }; let l = d.map(|d| ["A", "B"][d]); let k = k.as_str();
        let id = if let Some(x) = extra(&g, &low, l, ty == 0xb0) { Some(x) } else if g == "[Master]" && matches!(k, "crossfader" | "crossfadermsb") { Some("xfader".to_string()) } else if matches!(g.as_str(), "[Playlist]" | "[Library]") && matches!(k, "selectknob" | "selecttrackknob" | "movevertical" | "browse" | "browseknob" | "browseencoder" | "knob" | "rotaryselector") { Some("browse".into()) }
            else if g == "[Master]" && ty == 0xb0 && k.starts_with("head") && ["mix", "gain", "volume"].iter().any(|x| k.trim_start_matches("head").trim_start_matches('_') == *x) { Some(if k.contains("mix") { "cuemix" } else { "cuevol" }.into()) }
            else if let (Some(d), Some(l)) = (d, l) {
                if g.contains("EqualizerRack") && matches!(k, "parameter1" | "parameter2" | "parameter3") { Some(format!("{l}.{}", ["low", "mid", "high"][k.as_bytes()[9] as usize - 49])) } else if k == "eqknob" { idx.filter(|i| (1..4).contains(i)).map(|i| format!("{l}.{}", ["low", "mid", "high"][i - 1])) }
                else if let Some(h) = k.strip_prefix("hotcue_").and_then(|x| x.strip_suffix("_activate")).and_then(|x| x.parse::<u8>().ok()).filter(|h| (1..9).contains(h)) { Some(format!("{l}.hc{h}")) }
                else if ty == 0x90 && matches!(k, "padpress" | "hotcue" | "hotcues" | "hotcuebutton" | "hotcuebuttons" | "hotcuenactivate") { pads[d].push((st, no)); continue; }
                else { let w = strip(k, &["_msb", "msb", "_highvalue", "highvalue"]); let w = w.replace('_', ""); Some(match w.as_str() { "play" | "playpause" => "play", "cue" | "cuedefault" => "cue", "sync" | "syncenabled" | "syncpressed" | "beatsync" => "sync", "pfl" | "headphone" | "headphonecue" => "pfl", "volume" | "deckfader" => "vol", "pregain" | "gain" | "gainknob" => "gain", "rate" | "pitch" | "tempo" | "tempofader" | "temposlider" | "pitchfader" | "pitchslider" | "ratefader" | "rateslider" => "pitch", "load" | "loadselectedtrack" | "loadtrack" => "load", "loopin" => "in", "loopout" => "out", "loophalve" => "half", "loopdouble" => "double", "reloopexit" | "relooptoggle" => "reloop", "keylock" => "keylock", "wheeltouch" | "jogtouch" | "plattertouch" => "touch", "jog" | "wheel" | "platter" | "scratch" | "jogwheel" | "jogturn" | "wheelturn" | "scratchwheel" | "platterwheel" | "platterturn" | "wheelmove" | "jogmove" | "jogplattertick" => "jog", "bendwheel" | "jogringtick" => "bend", "filterlow" | "bass" => "low", "filtermid" | "mid" => "mid", "filterhigh" | "treble" => "high", "filter" | "filterknob" | "quickeffectknob" | "super1" => "filter", _ => continue }).map(|x| format!("{l}.{x}")) }
            } else { None };
        let Some(id) = id else { continue }; let cont = is_range(&id) || id == "browse" || id.ends_with(".jog") || id.ends_with(".bend"); if cont == (ty == 0x90) { continue; } if used.contains(&id) && !id.contains("jog") && !id.contains("touch") { continue; }
        let kk = key(st, if ty == 0xe0 { 0 } else { no }); if ty == 0xb0 && (32..64).contains(&no) && o.map.get(&key(st, no - 32)) == Some(&id) { continue; } if o.map.contains_key(&kk) { continue; }
        o.map.insert(kk, id.clone()); used.insert(id.clone()); let flip = has("invert"); if if id.ends_with(".pitch") { !flip && !has("script-binding") } else { flip } { o.inv.push(id); }
    }
    for (d, p) in pads.iter().enumerate() { let Some(&(st, _)) = p.first() else { continue }; let base = p.iter().filter(|x| x.0 == st).map(|x| x.1).min().unwrap(); for (s, n) in p { if *s == st && n - base < 8 { o.map.entry(key(*s, *n)).or_insert(format!("{}.hc{}", ["A", "B"][d], n - base + 1)); } } }
    let fine: Vec<String> = o.map.iter().filter(|(k, id)| { let (s, n) = unkey(k); s & 0xf0 == 0xb0 && (32..64).contains(&n) && o.map.get(&key(s, n - 32)) == Some(id) }).map(|x| x.0.clone()).collect(); for k in fine { o.map.remove(&k); }
    if o.map.is_empty() { Err("el mapa no tiene ningún mando que exista aquí".into()) } else { Ok(o) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rig(name: &str) -> Midi { let mut m = Midi::new(HashMap::new(), || {}); m.devs.push(Dev::new(name.into(), None)); m }
    fn play(m: &mut Midi, l: &[[u8; 3]], v: f32) -> Vec<Ev> { let mut ev = vec![]; for x in l { m.handle(0, x, &|_| Some(v), &mut ev); } ev }
    #[test] fn pioneer_buttons_faders_and_jog() {
        let mut m = rig("DDJ-400 MIDI 1"); assert_eq!(play(&mut m, &[[0x90, 0x0b, 127], [0x90, 0x0b, 0]], 0.5), [Ev::Down("A.play".into()), Ev::Up("A.play".into())]);
        let e = play(&mut m, &[[0xb1, 0x13, 100], [0xb1, 0x33, 64]], 0.787); assert!(matches!(&e[1], Ev::Set(i, v) if i == "B.vol" && (v - (100.0 * 128.0 + 64.0) / 16383.0).abs() < 1e-5), "{e:?}");
        assert_eq!(play(&mut m, &[[0x90, 0x36, 127], [0xb0, 0x22, 65], [0xb0, 0x21, 60]], 0.5), [Ev::Touch(0, true), Ev::Jog(0, 1.0 / 720.0, false), Ev::Jog(0, -4.0 / 720.0, true)]); assert_eq!(play(&mut m, &[[0xb6, 0x40, 1], [0xb6, 0x40, 127], [0x96, 0x47, 127]], 0.5), [Ev::Browse(1), Ev::Browse(-1), Ev::Load(1)]);
    }
    #[test] fn soft_takeover_waits() { let mut m = rig("DDJ-200"); play(&mut m, &[[0xb0, 0x13, 127]], 1.0); assert!(live(&mut m, &[[0xb0, 0x13, 120], [0xb0, 0x13, 110]], 0.3).is_empty()); assert_eq!(play(&mut m, &[[0xb0, 0x13, 30]], 0.3).len(), 1); }
    #[test] fn studio_2a_modes() {
        let mut m = rig("CMD Studio 2a"); assert_eq!(play(&mut m, &[[0xb3, 0x05, 65]], 0.5), [Ev::Browse(1)]); play(&mut m, &[[0x93, 0x23, 127]], 0.5); assert_eq!(play(&mut m, &[[0xb3, 0x05, 63]], 0.5), [Ev::Act(0, "tempo-knob".into(), -1)]);
        assert_eq!(play(&mut m, &[[0x93, 0x3a, 127]], 0.5), [Ev::Act(1, "loop-b1".into(), 1)]); play(&mut m, &[[0x93, 0x39, 127]], 0.5); assert_eq!(play(&mut m, &[[0x93, 0x3a, 127]], 0.5), [Ev::Act(1, "fx-b1".into(), 1)]); assert_eq!(play(&mut m, &[[0xb3, 0x33, 65]], 0.5), [Ev::Vinyl(1, 1.0 / 128.0, false)]);
        let l = m.devs[0].lights(&|i| i == "A.play", 0); assert_eq!((l["93:02"], l["93:32"]), (1, 2));
    }
    #[test] fn studio_2a_remembers_its_buttons() {
        let mut m = rig("CMD Studio 2a"); assert!(play(&mut m, &[[0x93, 0x22, 127]], 0.5).contains(&Ev::Saved)); play(&mut m, &[[0x93, 0x39, 127]], 0.5); let own = m.saved.clone(); let mut n = rig("CMD Studio 2a"); n.restore(own); assert!(n.devs[0].vinyl && n.devs[0].fx == [false, true]);
        assert_eq!(play(&mut n, &[[0xb3, 0x33, 65]], 0.5), [Ev::Vinyl(1, 1.0 / 128.0, true)]);
    }
    #[test] fn encuentra_el_mapa_de_cada_modelo() {
        for (d, m, ok) in [("DDJ-SB2 MIDI 1", "Pioneer DDJ-SB2", true), ("DDJ-SB", "Pioneer DDJ-SB2", false), ("DDJ-SB3", "Pioneer DDJ-SB2", false), ("DDJ-SX2", "DDJ-SX", false), ("DDJ-1000", "DDJ-100", false), ("Reloop Beatmix 2", "Reloop", false), ("Numark Mixtrack Pro 3", "Numark-Mixtrack-Pro-3", true), ("DJControl Inpulse 500", "DJControl Inpulse 500", true), ("MixTrack", "MixTrack", true), ("Teclado", "MIDI", false)] { assert_eq!(alike(d, m) > 0, ok, "{d} / {m}"); }
        if std::path::Path::new("/usr/share/mixxx/controllers/Pioneer-DDJ-SB2.midi.xml").exists() { let o = installed("DDJ-SB2").unwrap(); assert!(o.map.values().any(|v| v == "xfader") && o.map.values().any(|v| v == "A.vol"), "{}", o.map.len()); assert!(installed("Aparato Raro 77").is_none()); }
    }
    #[test] fn learns_an_unknown_device() {
        let mut m = rig("Mesa rara"); m.pick("A.play", true); assert!(play(&mut m, &[[0x91, 5, 127]], 0.5).contains(&Ev::Learned("A.play".into()))); m.pick("xfader", true); assert!(play(&mut m, &[[0xb0, 7, 10], [0xb0, 7, 12], [0xb0, 7, 30], [0xb0, 7, 60]], 0.5).contains(&Ev::Learned("xfader".into())));
        m.pick("A.jog", true); play(&mut m, &[[0xb0, 9, 1]; 100], 0.5); assert!(m.turned() && m.end_jog()); m.learn = None; assert_eq!(play(&mut m, &[[0x91, 5, 127], [0xb0, 9, 127]], 0.5), [Ev::Down("A.play".into()), Ev::Jog(0, -0.01, false)]); m.invert("xfader"); assert_eq!(play(&mut m, &[[0xb0, 7, 127]], 0.0), [Ev::Set("xfader".into(), 0.0)]);
    }
    /// Con algo sonando.
    fn live(m: &mut Midi, l: &[[u8; 3]], v: f32) -> Vec<Ev> { let mut ev = vec![]; for x in l { m.handle(0, x, &|i| Some(if i == "!live" { 1.0 } else { v }), &mut ev); } ev.retain(|e| !matches!(e, Ev::Status(_))); ev }
    #[test] fn el_primer_movimiento_no_salta() {
        let mut m = rig("DDJ-200"); assert_eq!(play(&mut m, &[[0xb0, 0x13, 127]], 0.3), [Ev::Set("A.vol".into(), 1.0)]);
        let mut m = rig("DDJ-200"); assert!(live(&mut m, &[[0xb0, 0x13, 127], [0xb0, 0x13, 90]], 0.3).is_empty()); assert_eq!(live(&mut m, &[[0xb0, 0x13, 30]], 0.3).len(), 1);
        // Un movimiento rápido que llega de golpe no pierde el final.
        let mut m = rig("DDJ-200"); let e = live(&mut m, &[[0xb0, 0x13, 64], [0xb0, 0x13, 90], [0xb0, 0x13, 127]], 0.5); assert_eq!(e.last(), Some(&Ev::Set("A.vol".into(), 1.0)));
    }
    #[test] fn el_byte_fino_no_se_adivina() {
        let mut m = rig("DDJ-400"); play(&mut m, &[[0xb0, 0x13, 100]], 0.787); assert!(play(&mut m, &[[0xb0, 0x04, 64], [0xb0, 0x33, 5]], 0.5).iter().all(|e| !matches!(e, Ev::Set(i, _) if i == "A.vol")));
        let mut m = rig("DDJ-400"); play(&mut m, &[[0xb0, 0x13, 100], [0xb0, 0x33, 5]], 0.787); let e = play(&mut m, &[[0xb0, 0x13, 99], [0xb0, 0x13, 98]], 0.787); assert!(matches!(e.last(), Some(Ev::Set(_, v)) if (v - 98.0 / 127.0).abs() < 1e-4), "{e:?}");
    }
    #[test] fn studio_2a_en_cualquier_canal() { let mut m = rig("CMD Studio 2a"); assert_eq!(play(&mut m, &[[0x90, 2, 127], [0x80, 2, 0]], 0.5), [Ev::Down("A.play".into()), Ev::Up("A.play".into())]); assert_eq!(m.devs[0].chan, 0); play(&mut m, &[[0x93, 2, 127]], 0.5); assert_eq!(m.devs[0].chan, 3); }
    #[test] fn dos_iguales_no_se_confunden() {
        let u = |l: &[(&str, &str)]| l.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect::<Vec<_>>(); let one = u(&[("DDJ-400", "DDJ-400:DDJ-400 MIDI 1 20:0")]);
        assert_eq!(call("DDJ-400", "DDJ-400:DDJ-400 MIDI 1 24:0", &one), "DDJ-400 (2)"); assert_eq!(call("DDJ-400", "DDJ-400:DDJ-400 MIDI 2 20:1", &one), "DDJ-400"); assert_eq!(call("Otro", "Otro", &one), "Otro"); assert_eq!(call("X", "X", &u(&[("X", "X"), ("X (2)", "X")])), "X (3)");
        assert_eq!((model("DDJ-400 (2)"), model("Mesa (A)"), model("X")), ("DDJ-400", "Mesa (A)", "X")); assert!(profile("DDJ-400 (2)").is_some());
    }
    #[test] fn botones_con_comando_y_funciones_nuevas() {
        let mut m = rig("Mesa rara"); let c = "=play ? loop 0.5 : deck 1 play"; m.pick(c, false); assert!(play(&mut m, &[[0x91, 5, 127]], 0.5).contains(&Ev::Learned(c.into()))); m.learn = None; assert_eq!(play(&mut m, &[[0x91, 5, 127], [0x91, 5, 0]], 0.5), [Ev::Down(c.into()), Ev::Up(c.into())]); assert_eq!(m.commands("Mesa rara").len(), 1); m.unbind("Mesa rara", "91:05"); assert!(play(&mut m, &[[0x91, 5, 127]], 0.5).is_empty());
        let mut m = rig("DDJ-FLX4"); assert_eq!(play(&mut m, &[[0x97, 0x60, 127], [0x99, 0x25, 127], [0x90, 0x10, 127]], 0.5), [Ev::Down("A.loop0.25".into()), Ev::Down("B.jump+4".into()), Ev::Down("A.in".into())]);
        let mut m = rig("DJControl Inpulse 300"); assert_eq!(play(&mut m, &[[0x96, 0x10, 127], [0x97, 0x74, 127]], 0.5), [Ev::Down("A.roll0.125".into()), Ev::Down("B.jump-4".into())]);
    }
    #[test] fn lee_loops_saltos_y_efectos_de_mixxx() {
        let c = |g: &str, k: &str, s: &str, n: &str| format!("<control><group>{g}</group><key>{k}</key><status>{s}</status><midino>{n}</midino></control>"); let x = format!("<MixxxControllerPreset><controller><controls>{}</controls></controller></MixxxControllerPreset>", [c("[Channel1]", "loop_in", "0x90", "1"), c("[Channel2]", "beatloop_0.5_toggle", "0x91", "2"), c("[Channel1]", "beatlooproll_0.25_activate", "0x90", "3"), c("[Channel1]", "beatjump_4_backward", "0x90", "4"), c("[EffectRack1_EffectUnit2_Effect3]", "enabled", "0x90", "5"), c("[Sampler3]", "cue_gotoandplay", "0x90", "6"), c("[Master]", "volume", "0xB0", "7"), c("[EffectRack1_EffectUnit1]", "mix", "0xB0", "8")].concat()); let o = parse_mixxx(&x).unwrap();
        let mut v: Vec<_> = o.map.values().map(String::as_str).collect(); v.sort(); assert_eq!(v, ["A.fxamt", "A.in", "A.jump-4", "A.roll0.25", "B.fx3", "B.loop0.5", "master", "pad3"]);
    }
    /// Los mapas instalados con Mixxx, si los hay.
    #[test] fn reads_mixxx_maps() { let (mut n, mut ok) = (0, 0); for d in ["/usr/share/mixxx/controllers".into(), dirs::home_dir().unwrap().join(".mixxx/controllers")] as [std::path::PathBuf; 2] { for f in std::fs::read_dir(d).into_iter().flatten().flatten() { if !f.file_name().to_string_lossy().ends_with(".midi.xml") { continue; } n += 1; if parse_mixxx(&String::from_utf8_lossy(&std::fs::read(f.path()).unwrap())).is_ok_and(|o| o.map.len() > 8) { ok += 1; } } } println!("mapas de Mixxx: {ok} de {n}"); assert!(ok * 10 >= n * 7); }
}
