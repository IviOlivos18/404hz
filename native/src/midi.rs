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
struct Dev { name: String, map: Map, inv: HashSet<String>, enc: Option<i32>, uenc: HashMap<String, i32>, ticks: f64, studio: bool, hi: HashMap<String, u8>, lsb: HashSet<String>, auto: HashMap<String, Vec<u8>>, taken: HashMap<String, (f32, f32)>, lit: HashMap<String, u8>, vinyl: bool, mode: bool, fx: [bool; 2] }
/// Aprendizaje: `id` es el control de pantalla que espera un mando.
#[derive(Default)]
pub struct Learn { pub id: Option<String>, pub wizard: bool, used: HashSet<String>, seen: HashMap<String, Vec<u8>>, last: String, dev: usize }
struct Link { port: String, _in: MidiInputConnection<()>, out: Option<MidiOutputConnection> }
pub struct Midi { devs: Vec<Dev>, links: Vec<Link>, tx: Sender<(String, Vec<u8>)>, rx: Receiver<(String, Vec<u8>)>, pub saved: HashMap<String, Own>, pub learn: Option<Learn>, scanned: Option<Instant>, lit: Instant, wake: Arc<dyn Fn() + Send + Sync>, pub error: Option<String> }

fn pioneer(full: bool) -> Map {
    let mut m = Map::new(); let mut p = |k: String, v: String| { m.insert(k, v); };
    for (k, v) in [("B6:1F", "xfader"), ("B6:17", "A.filter"), ("B6:18", "B.filter"), ("B6:0C", "cuemix")] { p(k.into(), v.into()); } if full { for (k, v) in [("B6:40", "browse"), ("96:46", "A.load"), ("96:47", "B.load")] { p(k.into(), v.into()); } }
    for (c, d) in ["A", "B"].iter().enumerate() {
        for (n, v) in [("0B", "play"), ("0C", "cue"), ("58", "sync"), ("54", "pfl"), ("36", "touch")] { p(format!("9{c}:{n}"), format!("{d}.{v}")); }
        for (n, v) in [("22", "jog"), ("23", "jog"), ("21", "bend"), ("00", "pitch"), ("13", "vol"), ("04", "gain"), ("07", "high"), ("0B", "mid"), ("0F", "low")] { p(format!("B{c}:{n}"), format!("{d}.{v}")); }
        let pad = if c == 1 { "99" } else { "97" }; for i in 0..8 { p(format!("{pad}:{i:02X}"), format!("{d}.hc{}", i + 1)); } if full { p(format!("{pad}:64"), format!("{d}.loop4")); }
    } m
}
fn hercules(mids: bool) -> Map {
    let mut m = Map::from([("B0:00".to_string(), "xfader".to_string()), ("B0:01".into(), "browse".into())]);
    for (c, d) in ["A", "B"].iter().enumerate() {
        for (n, v) in [("07", "play"), ("06", "cue"), ("05", "sync"), ("0C", "pfl"), ("0D", "load"), ("08", "touch")] { m.insert(format!("9{}:{n}", c + 1), format!("{d}.{v}")); }
        for (n, v) in [("0A", "jog"), ("09", "bend"), ("00", "vol"), ("05", "gain"), ("08", "pitch"), ("02", "low"), ("04", "high"), ("01", "filter")] { m.insert(format!("B{}:{n}", c + 1), format!("{d}.{v}")); }
        if mids { m.insert(format!("B{}:03", c + 1), format!("{d}.mid")); } else { m.insert(format!("9{}:09", c + 1), format!("{d}.loop4")); } for i in 0..if mids { 8 } else { 4 } { m.insert(format!("9{}:{i:02X}", c + 6), format!("{d}.hc{}", i + 1)); }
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
pub fn is_range(id: &str) -> bool { matches!(id, "xfader" | "master" | "cuemix" | "cuevol") || id.split_once('.').is_some_and(|(_, p)| matches!(p, "vol" | "gain" | "pitch" | "low" | "mid" | "high" | "filter" | "fxamt")) }

impl Dev {
    fn new(name: String, own: Option<&Own>) -> Self { let mut d = Self { name, ticks: 300.0, ..Default::default() }; d.refresh(own); d }
    fn refresh(&mut self, own: Option<&Own>) {
        self.map.clear(); self.inv.clear(); self.uenc.clear(); self.enc = None; self.ticks = 300.0;
        if let Some(p) = profile(&self.name) { self.map = p.map; self.enc = p.enc; self.ticks = p.ticks; self.studio = p.studio; self.inv = p.inv.iter().map(|s| s.to_string()).collect(); }
        (self.vinyl, self.mode, self.fx) = own.map_or_else(Default::default, |o| (o.vinyl, o.mode, o.fx));
        if let Some(o) = own { self.map.extend(o.map.clone()); self.inv.extend(o.inv.iter().cloned()); self.uenc = o.enc.clone(); if let Some(t) = o.ticks { self.ticks = t; } }
    }
    fn encoding(&mut self, k: &str, v: u8) -> i32 { if let Some(e) = self.uenc.get(k).copied().or(self.enc) { return e; } let l = self.auto.entry(k.into()).or_default(); if l.len() < 12 { l.push(v); } guess(l) }
    /// Toma suave: si la pantalla cambió el valor, el mando no actúa hasta alcanzarlo.
    fn absolute(&mut self, k: &str, id: &str, mut v: f32, get: &dyn Fn(&str) -> Option<f32>, ev: &mut Vec<Ev>) {
        let Some(now) = get(id) else { return }; if self.inv.contains(id) { v = 1.0 - v; }
        if let Some((set, raw)) = self.taken.get_mut(k) && (now - *set).abs() > 0.02 && (v - now).abs() > 0.05 && (*raw - now) * (v - now) > 0.0 { *raw = v; return; }
        ev.push(Ev::Set(id.into(), v)); self.taken.insert(k.into(), (v, v));
    }
    fn message(&mut self, m: &[u8], get: &dyn Fn(&str) -> Option<f32>, ev: &mut Vec<Ev>) {
        let (s, n, v) = (m[0], m.get(1).copied().unwrap_or(0), m.get(2).copied().unwrap_or(0)); let ty = s & 0xf0;
        if ty == 0xe0 { let k = key(s, 0); if let Some(id) = self.map.get(&k).cloned() { self.absolute(&k, &id, (v as f32 * 128.0 + n as f32) / 16383.0, get, ev); } return; }
        let cc = ty == 0xb0; let k = key(if cc { s } else { 0x90 | (s & 15) }, n); let down = if cc { v > 63 } else { ty == 0x90 && v > 0 };
        let Some(id) = self.map.get(&k).cloned() else {
            // Byte fino de un control de 14 bits.
            if cc && (32..64).contains(&n) { let h = key(s, n - 32); if let (Some(id), Some(hi)) = (self.map.get(&h).cloned(), self.hi.get(&h).copied()) && is_range(&id) { self.lsb.insert(h.clone()); self.absolute(&h, &id, (hi as f32 * 128.0 + v as f32) / 16383.0, get, ev); } } return;
        };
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
        if is_range(&id) { if cc { self.hi.insert(k.clone(), v); if !self.lsb.contains(&k) { self.absolute(&k, &id, v as f32 / 127.0, get, ev); } } } else { ev.push(if down { Ev::Down(id) } else { Ev::Up(id) }); }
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
        for i in (0..self.links.len()).rev() { if !ports.iter().any(|p| p.0 == self.links[i].port) { self.links.remove(i); let n = self.devs.remove(i).name; ev.push(Ev::Status(format!("{n} desconectado"))); ev.push(Ev::Gone(n)); } }
        for (id, full) in ports { if self.links.iter().any(|l| l.port == id) { continue; }
            // ALSA añade «cliente:puerto 20:0» al nombre: se queda lo estable.
            let name = full.split(':').next().unwrap_or(&full).trim().to_string(); let mut log = None; let inp = new()?; let Some(port) = inp.find_port_by_id(&id) else { continue }; let (tx, wake, me) = (self.tx.clone(), self.wake.clone(), id.clone());
            let c = match inp.connect(&port, "404 Hz", move |_, m, _| { let _ = tx.send((me.clone(), m.to_vec())); wake(); }, ()) { Ok(c) => c, Err(e) => { ev.push(Ev::Status(format!("{name}: {e}"))); continue; } };
            let out = MidiOutput::new("404 Hz").ok().and_then(|o| { let p = o.ports().into_iter().find(|p| o.port_name(p).is_ok_and(|n| n == full || n.split(':').next().map(str::trim) == Some(&name)))?; o.connect(&p, "404 Hz luces").ok() });
            if profile(&name).is_none() && self.saved.get(&name).is_none_or(|o| o.map.is_empty()) && let Some(o) = installed(&name) { let n = o.map.len(); self.install(&name, o); ev.push(Ev::Saved); log = Some(n); }
            let known = profile(&name).is_some() || self.saved.get(&name).is_some_and(|o| o.map.len() > 8); if !known { ev.push(Ev::New(name.clone())); } ev.push(Ev::Status(if let Some(n) = log { format!("{name} listo: {n} mandos, con el mapa de Mixxx de esta computadora") } else if known { format!("{name} conectado, perfil listo") } else { format!("{name} conectado. Abre Configuración › Controlador y usa el asistente") }));
            let d = Dev::new(name.clone(), self.saved.get(&name)); if d.studio { ev.push(Ev::Starts); } ev.push(Ev::Here(name)); self.devs.push(d); self.links.push(Link { port: id, _in: c, out });
        } Ok(())
    }
    pub fn tick(&mut self, get: &dyn Fn(&str) -> Option<f32>, on: &dyn Fn(&str) -> bool, ms: u128) -> Vec<Ev> {
        let mut ev = vec![]; if self.scanned.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) { self.error = self.scan(&mut ev).err(); self.scanned = Some(Instant::now()); }
        while let Ok((port, m)) = self.rx.try_recv() { if let Some(i) = self.links.iter().position(|l| l.port == port) { self.handle(i, &m, get, &mut ev); } }
        if self.lit.elapsed() > Duration::from_millis(60) { self.lit = Instant::now(); for (d, l) in self.devs.iter_mut().zip(&mut self.links) { let Some(out) = &mut l.out else { continue }; for (k, v) in d.lights(on, ms) { if d.lit.get(&k) != Some(&v) { let (s, n) = unkey(&k); let _ = out.send(&[s, n, v]); d.lit.insert(k, v); } } } } ev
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
    pub fn install(&mut self, name: &str, o: Own) -> usize { let n = o.map.len(); let u = self.saved.entry(name.into()).or_default(); u.map.extend(o.map); u.enc.extend(o.enc); for i in o.inv { if !u.inv.contains(&i) { u.inv.push(i); } } if o.ticks.is_some() { u.ticks = o.ticks; } self.refresh(); n }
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
        let k = [stem, part("<name>", "</name>"), part("<controller id=\"", "\"")].iter().map(|s| alike(dev, s)).max().unwrap_or(0); if k > 0 && best.iter().all(|b| b.0 < k) && let Ok(o) = parse_mixxx(&x) && o.map.len() > 8 { best.push((k, o)); }
    } } best.pop().map(|b| b.1)
}
/// Lee un mapa .midi.xml de Mixxx y se queda con los mandos que existen aquí.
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
        let id = if g == "[Master]" && matches!(k, "crossfader" | "crossfadermsb") { Some("xfader".to_string()) } else if matches!(g.as_str(), "[Playlist]" | "[Library]") && matches!(k, "selectknob" | "selecttrackknob" | "movevertical" | "browse" | "browseknob" | "browseencoder" | "knob" | "rotaryselector") { Some("browse".into()) }
            else if g == "[Master]" && ty == 0xb0 && k.starts_with("head") && ["mix", "gain", "volume"].iter().any(|x| k.trim_start_matches("head").trim_start_matches('_') == *x) { Some(if k.contains("mix") { "cuemix" } else { "cuevol" }.into()) }
            else if let (Some(d), Some(l)) = (d, l) {
                if g.contains("EqualizerRack") && matches!(k, "parameter1" | "parameter2" | "parameter3") { Some(format!("{l}.{}", ["low", "mid", "high"][k.as_bytes()[9] as usize - 49])) } else if k == "eqknob" { idx.filter(|i| (1..4).contains(i)).map(|i| format!("{l}.{}", ["low", "mid", "high"][i - 1])) }
                else if let Some(h) = k.strip_prefix("hotcue_").and_then(|x| x.strip_suffix("_activate")).and_then(|x| x.parse::<u8>().ok()).filter(|h| (1..9).contains(h)) { Some(format!("{l}.hc{h}")) }
                else if ty == 0x90 && matches!(k, "padpress" | "hotcue" | "hotcues" | "hotcuebutton" | "hotcuebuttons" | "hotcuenactivate") { pads[d].push((st, no)); continue; }
                else { let w = strip(k, &["_msb", "msb", "_highvalue", "highvalue"]); let w = w.replace('_', ""); Some(match w.as_str() { "play" | "playpause" => "play", "cue" | "cuedefault" => "cue", "sync" | "syncenabled" | "syncpressed" | "beatsync" => "sync", "pfl" | "headphone" | "headphonecue" => "pfl", "volume" | "deckfader" => "vol", "pregain" | "gain" | "gainknob" => "gain", "rate" | "pitch" | "tempo" | "tempofader" | "temposlider" | "pitchfader" | "pitchslider" | "ratefader" | "rateslider" => "pitch", "load" | "loadselectedtrack" | "loadtrack" => "load", "beatloop4activate" | "beatloop4toggle" => "loop4", "wheeltouch" | "jogtouch" | "plattertouch" => "touch", "jog" | "wheel" | "platter" | "scratch" | "jogwheel" | "jogturn" | "wheelturn" | "scratchwheel" | "platterwheel" | "platterturn" | "wheelmove" | "jogmove" | "jogplattertick" => "jog", "bendwheel" | "jogringtick" => "bend", "filterlow" | "bass" => "low", "filtermid" | "mid" => "mid", "filterhigh" | "treble" => "high", "filter" | "filterknob" | "quickeffectknob" | "super1" => "filter", _ => continue }).map(|x| format!("{l}.{x}")) }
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
    #[test] fn soft_takeover_waits() { let mut m = rig("DDJ-200"); play(&mut m, &[[0xb0, 0x13, 127]], 1.0); assert!(play(&mut m, &[[0xb0, 0x13, 120], [0xb0, 0x13, 110]], 0.3).is_empty()); assert_eq!(play(&mut m, &[[0xb0, 0x13, 30]], 0.3).len(), 1); }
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
        m.pick("A.jog", true); play(&mut m, &[[0xb0, 9, 1]; 100], 0.5); assert!(m.turned() && m.end_jog()); m.learn = None; assert_eq!(play(&mut m, &[[0x91, 5, 127], [0xb0, 9, 127]], 0.5), [Ev::Down("A.play".into()), Ev::Jog(0, -0.01, false)]); m.invert("xfader"); assert_eq!(play(&mut m, &[[0xb0, 7, 127]], 0.5), [Ev::Set("xfader".into(), 0.0)]);
    }
    /// Los mapas instalados con Mixxx, si los hay.
    #[test] fn reads_mixxx_maps() { let (mut n, mut ok) = (0, 0); for d in ["/usr/share/mixxx/controllers".into(), dirs::home_dir().unwrap().join(".mixxx/controllers")] as [std::path::PathBuf; 2] { for f in std::fs::read_dir(d).into_iter().flatten().flatten() { if !f.file_name().to_string_lossy().ends_with(".midi.xml") { continue; } n += 1; if parse_mixxx(&String::from_utf8_lossy(&std::fs::read(f.path()).unwrap())).is_ok_and(|o| o.map.len() > 8) { ok += 1; } } } println!("mapas de Mixxx: {ok} de {n}"); assert!(ok * 10 >= n * 7); }
}
