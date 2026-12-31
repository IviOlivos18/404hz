//! Salidas de sonido: qué señal va a qué canales de qué tarjeta. También graba a WAV.
use crate::{dsp::S, mixer::{Mixer, Shared}};
use cpal::{FromSample, SampleFormat, SizedSample, traits::{DeviceTrait, HostTrait, StreamTrait}};
use crossbeam_queue::ArrayQueue;
use serde::{Deserialize, Serialize};
use std::{io::{Seek, SeekFrom, Write}, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed}}, time::Duration};

pub struct Output { _streams: Vec<cpal::Stream>, pub sr: f64, pub channels: u16, pub name: String, pub latency_ms: f64, pub warn: String }
/// Reparto fijo del móvil. 0 = solo master, 1 = cascos en los canales 3-4, 2 = master a la izquierda y cascos a la derecha.
pub type Mode = Arc<AtomicU8>;
/// Señales, en el orden en que viajan por cada muestra.
pub const MASTER: u8 = 0;
pub const CUE: u8 = 1;
pub const DECK_A: u8 = 2;
/// Destinos: 0 = canales 1 y 2, 1 = 3 y 4… Desde aquí, un solo canal en mono: MONO = canal 1, MONO + 1 = canal 2…
pub const MONO: u8 = 16;
/// Una línea de la tabla de sonido. Sin tarjeta es la del sistema.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Route { pub src: u8, pub card: Option<String>, pub to: u8 }
impl Route { pub fn needs(&self) -> u16 { if self.to >= MONO { (self.to - MONO) as u16 + 1 } else { self.to as u16 * 2 + 2 } } }
/// El reparto de las versiones anteriores, que solo guardaban tarjeta y modo.
pub fn preset(mode: u8, card: Option<String>) -> Vec<Route> {
    let l: &[(u8, u8)] = match mode { 1 => &[(MASTER, 0), (CUE, 1)], 2 => &[(MASTER, MONO), (CUE, MONO + 1)], 3 => &[(DECK_A, 0), (DECK_A + 1, 1)], _ => &[(MASTER, 0)] };
    l.iter().map(|(s, t)| Route { src: *s, card: card.clone(), to: *t }).collect()
}
/// A qué conexión se parece un reparto, aunque cada señal salga por una tarjeta distinta.
pub fn shape(l: &[Route]) -> Option<usize> {
    let mut s: Vec<u8> = l.iter().map(|r| r.src).collect(); s.sort_unstable(); match s[..] { [MASTER] => Some(0), [MASTER, CUE] => Some(if l.iter().all(|r| r.to >= MONO) { 2 } else { 1 }), [a, b] if a == DECK_A && b == DECK_A + 1 => Some(3), _ => None }
}
pub fn to_name(to: u8) -> String { if to >= MONO { format!("Solo {}", to - MONO + 1) } else { format!("{} y {}", to * 2 + 1, to * 2 + 2) } }

type Frame = [S; 4];
type Ring = Arc<ArrayQueue<Frame>>;
enum Plan { Phone(Mode), Fixed(Vec<(u8, u8)>) }

/// Tarjetas con sus canales. ALSA repite nombres: cuenta la entrada con más canales.
pub fn cards() -> Vec<(String, u16)> {
    let mut v: Vec<(String, u16)> = vec![]; for d in cpal::default_host().output_devices().into_iter().flatten() { let Ok(n) = d.description().map(|x| x.name().to_string()) else { continue }; /* ALSA mezcla las tarjetas con piezas internas suyas, que no son salidas. */ if cfg!(target_os = "linux") && d.description().is_ok_and(|x| x.driver().is_some_and(|s| !s.contains("CARD="))) { continue; } let c = d.default_output_config().map_or(0, |c| c.channels()); match v.iter_mut().find(|x| x.0 == n) { Some(x) => x.1 = x.1.max(c), None => v.push((n, c)) } } v
}
#[cfg(not(target_os = "android"))]
/// La tarjeta de 4 canales del propio controlador, si la tiene. Los nombres son «Studio 2A, USB Audio» o «Altavoces (Studio 2A)».
pub fn card_of(controller: &str, cards: &[(String, u16)]) -> Option<String> {
    let base = crate::midi::model(controller).to_lowercase().replace(" midi", ""); let base = base.trim(); if base.len() < 4 { return None; } cards.iter().find(|(n, c)| *c >= 4 && n.to_lowercase().contains(base)).map(|x| x.0.clone())
}

fn put<T: SizedSample + FromSample<f32>>(f: &mut [T], s: &Frame, plan: &[(u8, u8)]) {
    let ch = f.len(); let mut v = [0f32; 32];
    for &(src, to) in plan { let x = s[src as usize & 3]; let mono = (x[0] + x[1]) * 0.5; if to >= MONO { if let Some(o) = v.get_mut((to - MONO) as usize) { *o += mono; } } else if ch == 1 { if to == 0 { v[0] += mono; } } else { let c = to as usize * 2; for k in 0..2 { if let Some(o) = v.get_mut(c + k) { *o += x[k]; } } } }
    for (i, o) in f.iter_mut().enumerate() { *o = T::from_sample(v.get(i).copied().unwrap_or(0.0).clamp(-1.0, 1.0)); }
}
/// El motor vive aparte de las tarjetas: al cambiar de salida pasa de una a otra en marcha, sin recargar ni parar nada.
pub struct Desk { mixer: Mutex<Option<Mixer>>, owner: AtomicU64, next: AtomicU64, last: AtomicU64, pub cuts: AtomicU32, pub block: AtomicU32 }
impl Desk {
    pub fn new() -> Arc<Self> { Arc::new(Self { mixer: Mutex::new(None), owner: 0.into(), next: 0.into(), last: 0.into(), cuts: 0.into(), block: 256.into() }) }
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Mixer>> { self.mixer.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Frecuencia del motor: la fija la primera tarjeta y ya no cambia.
    pub fn rate(&self) -> Option<f64> { self.lock().as_ref().map(|m| m.sr) }
    pub fn settle(&self, sr: f64, sh: &Arc<Shared>) -> f64 { self.lock().get_or_insert_with(|| Mixer::new(sr, sh.clone())).sr }
}
/// En Linux el sonido pide turno preferente si el sistema lo permite; en Windows y Mac ya lo da la salida.
fn hurry() { #[cfg(target_os = "linux")] unsafe { let p = libc::sched_param { sched_priority: 10 }; let _ = libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_RR | libc::SCHED_RESET_ON_FORK, &p); } }
/// Cúbica entre cuatro muestras.
fn curve(h: &[Frame; 4], t: f32) -> Frame { let mut o = [[0.0; 2]; 4]; for (s, o) in o.iter_mut().enumerate() { for (k, o) in o.iter_mut().enumerate() { let [a, b, c, d] = h.map(|f| f[s][k]); *o = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a))); } } o }
const PART: usize = 256;
/// Saca muestras del motor a la frecuencia de la tarjeta.
struct Tap { a: Vec<S>, b: Vec<S>, at: usize, n: usize, step: f64, frac: f64, h: [Frame; 4], rings: Vec<Ring> }
impl Tap {
    fn new(step: f64, rings: Vec<Ring>) -> Self { Self { a: vec![[0.0; 2]; PART], b: vec![[0.0; 2]; PART], at: 0, n: 0, step, frac: 0.0, h: [[[0.0; 2]; 4]; 4], rings } }
    fn pull(&mut self, m: &mut Mixer, left: usize) -> Frame {
        if self.at == self.n { self.n = left.clamp(1, PART); self.at = 0; m.process(&mut self.a[..self.n], &mut self.b[..self.n]); }
        let i = self.at; self.at += 1; let s = [self.a[i], self.b[i], m.tap[0][i], m.tap[1][i]]; for r in &self.rings { let _ = r.push(s); } s
    }
    /// `left`: muestras que aún pide este bloque, para no adelantar al motor más de lo justo.
    fn next(&mut self, m: &mut Mixer, left: usize) -> Frame {
        if self.step == 1.0 { return self.pull(m, left); }
        self.frac += self.step; while self.frac >= 1.0 { let need = ((left as f64 * self.step + 1.0 - self.frac.fract()) as usize).max(1); let x = self.pull(m, need); self.h.rotate_left(1); self.h[3] = x; self.frac -= 1.0; } curve(&self.h, self.frac as f32)
    }
}
const FADE: usize = 96;
/// La tarjeta principal marca el ritmo: mezcla y reparte a las demás. Calla hasta que le toca y se apaga suave al ceder el turno.
fn main_stream<T: SizedSample + FromSample<f32>>(dev: &cpal::Device, cfg: cpal::StreamConfig, sh: Arc<Shared>, desk: Arc<Desk>, me: u64, plan: Plan, rings: Vec<Ring>) -> Result<cpal::Stream, String> {
    let ch = cfg.channels as usize; let sr = desk.settle(cfg.sample_rate as f64, &sh); let mut tap = Tap::new(sr / cfg.sample_rate as f64, rings); let (mut quick, mut on, mut tail, mut left) = (false, false, [[0f32; 2]; 4], 0usize); let d2 = desk.clone();
    dev.build_output_stream(cfg, move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        if !quick { quick = true; hurry(); }
        let plan: &[(u8, u8)] = match &plan { Plan::Fixed(p) => p, Plan::Phone(m) => match m.load(Relaxed) { 1 => &[(MASTER, 0), (CUE, 1)], 2 => &[(MASTER, MONO), (CUE, MONO + 1)], _ => &[(MASTER, 0)] } };
        // El turno se mira con el motor en la mano: dos tarjetas nunca lo mueven a la vez.
        let mut g = desk.lock(); if desk.next.load(Relaxed) == me { desk.owner.store(me, Relaxed); } let mine = desk.owner.load(Relaxed) == me; if mine != on { on = mine; left = FADE; }
        if let (true, Some(m)) = (mine, g.as_mut()) {
            let n = data.len() / ch; for (i, f) in data.chunks_mut(ch).enumerate() { let mut s = tap.next(m, n - i); tail = s; if left > 0 { left -= 1; let k = 1.0 - left as f32 / FADE as f32; for x in s.iter_mut().flatten() { *x *= k; } } put(f, &s, plan); }
        } else { drop(g); for f in data.chunks_mut(ch) { let k = left as f32 / FADE as f32; left = left.saturating_sub(1); put(f, &tail.map(|x| x.map(|x| x * k)), plan); } }
    }, move |e| { if e.kind() == cpal::ErrorKind::Xrun { d2.cuts.fetch_add(1, Relaxed); } else { eprintln!("sonido: {e}"); } }, None).map_err(|e| e.to_string())
}
/// Cada tarjeta tiene su propio reloj: las secundarias estiran o encogen el sonido una pizca para no vaciarse ni acumular retraso.
struct Follow { ring: Ring, step: f64, frac: f64, h: [Frame; 4], on: bool, goal: usize, fill: f64, adj: f64 }
const GOAL: usize = 1536;
impl Follow {
    fn new(ring: Ring, step: f64) -> Self { Self { ring, step, frac: 0.0, h: [[[0.0; 2]; 4]; 4], on: false, goal: GOAL, fill: GOAL as f64, adj: 1.0 } }
    fn block(&mut self) { if self.on { self.fill += (self.ring.len() as f64 - self.fill) * 0.02; self.adj = 1.0 + ((self.fill / self.goal as f64 - 1.0) * 0.01).clamp(-0.004, 0.004); } }
    fn next(&mut self) -> Frame {
        if !self.on { if self.ring.len() < self.goal { return [[0.0; 2]; 4]; } while self.ring.len() > self.goal { self.ring.pop(); } self.on = true; self.fill = self.goal as f64; self.adj = 1.0; }
        self.frac += self.step * self.adj; while self.frac >= 1.0 { let Some(x) = self.ring.pop() else { self.on = false; self.frac = 0.0; self.h = [[[0.0; 2]; 4]; 4]; self.goal = (self.goal + 512).min(6144); return self.h[0]; }; self.h.rotate_left(1); self.h[3] = x; self.frac -= 1.0; }
        curve(&self.h, self.frac as f32)
    }
}
fn side_stream<T: SizedSample + FromSample<f32>>(dev: &cpal::Device, cfg: cpal::StreamConfig, plan: Vec<(u8, u8)>, ring: Ring, from: f64) -> Result<cpal::Stream, String> {
    let ch = cfg.channels as usize; let mut f = Follow::new(ring, from / cfg.sample_rate as f64);
    dev.build_output_stream(cfg, move |data: &mut [T], _: &cpal::OutputCallbackInfo| { f.block(); for o in data.chunks_mut(ch) { let s = f.next(); put(o, &s, &plan); } }, |e| eprintln!("sonido: {e}"), None).map_err(|e| e.to_string())
}

fn find(name: Option<&str>, want: u16) -> Result<Vec<cpal::Device>, String> {
    let host = cpal::default_host(); let Some(n) = name else { return Ok(vec![host.default_output_device().ok_or("no hay ninguna salida de sonido")?]) };
    let mut l: Vec<_> = host.output_devices().map_err(|e| e.to_string())?.filter(|d| d.description().is_ok_and(|x| x.name() == n)).collect(); if l.is_empty() { return Err(format!("no encuentro la salida {n}")); }
    // ALSA repite cada tarjeta con varios nombres; más allá de los canales 1 y 2 va primero la entrada directa, la única que los tiene seguros.
    if want > 2 { l.sort_by_key(|d| { let direct = d.description().is_ok_and(|x| x.driver().is_some_and(|s| s.starts_with("hw:"))); (!d.default_output_config().is_ok_and(|c| c.channels() >= want), !direct) }); } Ok(l)
}
struct Opened { stream: cpal::Stream, sr: f64, channels: u16, name: String, latency_ms: f64 }
fn start(dev: &cpal::Device, want: Option<u16>, desk: &Desk, make: &dyn Fn(&cpal::Device, cpal::StreamConfig, SampleFormat) -> Result<cpal::Stream, String>) -> Result<Opened, String> {
    let def = dev.default_output_config().map_err(|e| e.to_string())?; let all: Vec<_> = dev.supported_output_configs().map_err(|e| e.to_string())?.collect(); /* Mejor la frecuencia del motor, si la tarjeta la admite. */ let sr = desk.rate().map(|r| r as u32).filter(|r| all.iter().any(|c| c.min_sample_rate() <= *r && c.max_sample_rate() >= *r)).unwrap_or(def.sample_rate()); let want = want.unwrap_or(1).max(def.channels().clamp(1, 2));
    let list: Vec<_> = all.into_iter().filter(|c| c.min_sample_rate() <= sr && c.max_sample_rate() >= sr).collect();
    let rank = |f: SampleFormat| match f { SampleFormat::F32 => 0, SampleFormat::I32 => 1, SampleFormat::I16 => 2, _ => 9 };
    let Some(pick) = list.iter().filter(|c| c.channels() >= want && rank(c.sample_format()) < 9).min_by_key(|c| (c.channels(), rank(c.sample_format()))) else { return Err(if want > 2 { format!("esta tarjeta no tiene {want} canales") } else { "esta salida no ofrece un formato conocido".into() }) };
    let name = dev.description().map(|d| d.name().to_string()).unwrap_or_default(); let mut last = String::new();
    // Bloques cortos para que responda al tacto; si la tarjeta no los admite, los que ella prefiera.
    let least = desk.block.load(Relaxed); for size in [256, 512, 1024].into_iter().filter(|n| *n >= least).map(cpal::BufferSize::Fixed).chain([cpal::BufferSize::Default]) {
        let cfg = cpal::StreamConfig { channels: pick.channels(), sample_rate: sr, buffer_size: size };
        match make(dev, cfg, pick.sample_format()).and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) { Ok(stream) => return Ok(Opened { stream, sr: sr as f64, channels: pick.channels(), name, latency_ms: if let cpal::BufferSize::Fixed(n) = size { n as f64 / sr as f64 * 1000.0 } else { 0.0 } }), Err(e) => last = e }
    }
    Err(last)
}
fn first(name: Option<&str>, want: Option<u16>, desk: &Desk, make: &dyn Fn(&cpal::Device, cpal::StreamConfig, SampleFormat) -> Result<cpal::Stream, String>) -> Result<Opened, String> { let mut last = String::new(); for d in find(name, want.unwrap_or(2))? { match start(&d, want, desk, make) { Ok(o) => return Ok(o), Err(e) => last = e } } Err(last) }

/// Salida del móvil: una tarjeta y el reparto de `mode`, que puede cambiar en marcha.
pub fn open(name: Option<&str>, mode: Mode, sh: Arc<Shared>) -> Result<Output, String> {
    let desk = Desk::new(); let o = first(name, (mode.load(Relaxed) == 1).then_some(4), &desk, &|d, c, f| { let p = Plan::Phone(mode.clone()); match f { SampleFormat::F32 => main_stream::<f32>(d, c, sh.clone(), desk.clone(), 1, p, vec![]), SampleFormat::I32 => main_stream::<i32>(d, c, sh.clone(), desk.clone(), 1, p, vec![]), _ => main_stream::<i16>(d, c, sh.clone(), desk.clone(), 1, p, vec![]) } })?;
    desk.next.store(1, Relaxed); Ok(Output { _streams: vec![o.stream], sr: desk.rate().unwrap_or(o.sr), channels: o.channels, name: o.name, latency_ms: o.latency_ms, warn: String::new() })
}
/// Abre todas las tarjetas de la tabla. Manda la del Master; si una secundaria falla se avisa en `warn` y el resto suena.
/// Si la del Master no se deja abrir (en Linux, casi siempre porque ya la usa el sistema), el Master sale por la del sistema y los audífonos siguen en la suya.
#[cfg(not(target_os = "android"))]
pub fn open_routes(l: &[Route], sh: Arc<Shared>, desk: &Arc<Desk>) -> Result<Output, String> {
    let e = match open_exact(l, sh.clone(), desk) { Ok(o) => return Ok(o), Err(e) => e };
    let main = l.iter().find(|r| r.src == MASTER).or(l.first()).and_then(|r| r.card.clone());
    if main.is_none() || !l.iter().any(|r| r.card != main) || l.iter().any(|r| r.card == main && r.needs() > 2) { return Err(e); }
    let other: Vec<Route> = l.iter().map(|r| Route { card: r.card.clone().filter(|_| r.card != main), ..r.clone() }).collect(); eprintln!("sonido: {}: {e}; el Master va por la del sistema", main.unwrap_or_default()); open_exact(&other, sh, desk)
}
#[cfg(not(target_os = "android"))]
fn open_exact(l: &[Route], sh: Arc<Shared>, desk: &Arc<Desk>) -> Result<Output, String> {
    let me = desk.last.fetch_add(1, Relaxed) + 1;
    let main = l.iter().find(|r| r.src == MASTER).or(l.first()).ok_or("la tabla de sonido está vacía")?.card.clone(); let mut side: Vec<Option<String>> = vec![]; for r in l { if r.card != main && !side.contains(&r.card) { side.push(r.card.clone()); } }
    let plan = |c: &Option<String>| l.iter().filter(|r| r.card == *c).map(|r| (r.src, r.to)).collect::<Vec<_>>(); let need = |c: &Option<String>| l.iter().filter(|r| r.card == *c).map(Route::needs).max();
    let rings: Vec<Ring> = side.iter().map(|_| Arc::new(ArrayQueue::new(8192))).collect();
    let o = first(main.as_deref(), need(&main), desk, &|d, c, f| { let p = Plan::Fixed(plan(&main)); match f { SampleFormat::F32 => main_stream::<f32>(d, c, sh.clone(), desk.clone(), me, p, rings.clone()), SampleFormat::I32 => main_stream::<i32>(d, c, sh.clone(), desk.clone(), me, p, rings.clone()), _ => main_stream::<i16>(d, c, sh.clone(), desk.clone(), me, p, rings.clone()) } })?;
    let sr = desk.rate().unwrap_or(o.sr); let mut out = Output { _streams: vec![o.stream], sr, channels: o.channels, name: o.name, latency_ms: o.latency_ms, warn: String::new() };
    for (card, ring) in side.iter().zip(&rings) {
        match first(card.as_deref(), need(card), desk, &|d, c, f| match f { SampleFormat::F32 => side_stream::<f32>(d, c, plan(card), ring.clone(), sr), SampleFormat::I32 => side_stream::<i32>(d, c, plan(card), ring.clone(), sr), _ => side_stream::<i16>(d, c, plan(card), ring.clone(), sr) }) { Ok(o) => out._streams.push(o.stream), Err(e) => out.warn = format!("{} no se pudo abrir: {e}", card.as_deref().unwrap_or("La salida del sistema")) }
    } /* Todo listo: la nueva toma el turno en cuanto pida sonido; hasta entonces sigue la vieja. */ desk.next.store(me, Relaxed); Ok(out)
}

/// Graba el master en WAV de 24 bits hasta que `recording` se apaga.
pub fn record(sh: Arc<Shared>, path: PathBuf, sr: u32) -> std::io::Result<std::thread::JoinHandle<std::io::Result<()>>> {
    while sh.rec.pop().is_some() {} sh.lost.store(false, Relaxed);
    let mut f = std::io::BufWriter::new(std::fs::File::create(&path)?); let head = move |n: u32| { let mut h = b"RIFF".to_vec(); h.extend((36 + n).to_le_bytes()); h.extend(b"WAVEfmt "); h.extend(16u32.to_le_bytes()); h.extend(1u16.to_le_bytes()); h.extend(2u16.to_le_bytes()); h.extend(sr.to_le_bytes()); h.extend((sr * 6).to_le_bytes()); h.extend(6u16.to_le_bytes()); h.extend(24u16.to_le_bytes()); h.extend(b"data"); h.extend(n.to_le_bytes()); h };
    f.write_all(&head(0))?; sh.recording.store(true, Relaxed);
    Ok(std::thread::spawn(move || {
        let mut n = 0u32;
        loop {
            let on = sh.recording.load(Relaxed); while let Some(s) = sh.rec.pop() { for x in s { f.write_all(&((x * 8388607.0) as i32).to_le_bytes()[..3])?; } n = n.saturating_add(6); }
            if !on || n > u32::MAX - 60_000_000 { sh.recording.store(false, Relaxed); break; } std::thread::sleep(Duration::from_millis(40));
        }
        f.seek(SeekFrom::Start(0))?; f.write_all(&head(n))?; f.flush()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Al pasar el motor a otra tarjeta no se pierde ni se repite una muestra, también con otra frecuencia.
    #[test] fn el_motor_sigue_al_cambiar_de_tarjeta() {
        let sh = Shared::new(); let desk = Desk::new(); desk.settle(48000.0, &sh); let l: Vec<f32> = (0..480000).map(|i| (std::f64::consts::TAU * 440.0 * i as f64 / 48000.0).sin() as f32 * 0.5).collect(); sh.send(crate::mixer::Cmd::Load(0, Arc::new(crate::dsp::Pcm { r: l.clone(), l, far: None }), 120.0, 0.0)); sh.send(crate::mixer::Cmd::Cross(0.0)); sh.send(crate::mixer::Cmd::Play(0, true));
        for (step, jump) in [(1.0, 0.045), (48000.0 / 44100.0, 0.05)] { let mut g = desk.lock(); let m = g.as_mut().unwrap(); let (mut a, mut b) = (Tap::new(1.0, vec![]), Tap::new(step, vec![])); let mut v = vec![]; for i in 0..48128 { v.push(a.next(m, 256 - i % 256)[0][0]); } let p = m.sr; for i in 0..48128 { v.push(b.next(m, 256 - i % 256)[0][0]); } assert_eq!(p, 48000.0); let peak = v[24000..].iter().fold(0f32, |x, y| x.max(y.abs())); assert!(peak > 0.2); let mid = 48128; for (i, w) in v[24000..].windows(2).enumerate() { let at = i + 24000; if step != 1.0 && (mid - 1..mid + 5).contains(&at) { continue; } assert!((w[1] - w[0]).abs() < jump * peak / 0.5 * 1.6, "salto en {at}: {} → {}", w[0], w[1]); } }
    }
    #[test] fn sends_each_signal_to_its_channels() {
        let s: Frame = [[0.1, 0.2], [0.3, 0.5], [0.6, 0.6], [0.7, 0.7]]; let go = |ch: usize, l: &[Route]| { let mut f = vec![9f32; ch]; put(&mut f, &s, &l.iter().map(|r| (r.src, r.to)).collect::<Vec<_>>()); f };
        assert_eq!(go(4, &preset(0, None)), [0.1, 0.2, 0.0, 0.0]); assert_eq!(go(4, &preset(1, None)), [0.1, 0.2, 0.3, 0.5]); assert_eq!(go(4, &preset(3, None)), [0.6, 0.6, 0.7, 0.7]); let m = go(2, &preset(2, None)); assert!((m[0] - 0.15).abs() < 1e-6 && (m[1] - 0.4).abs() < 1e-6); assert!((go(1, &preset(0, None))[0] - 0.15).abs() < 1e-6);
    }
    /// Dos relojes que difieren un 0,1 % durante cinco minutos: ni cortes ni retraso creciente, y el tono no cambia.
    #[test] fn second_card_keeps_up() {
        for (from, to, drift) in [(48000.0, 44100.0, 1.001), (44100.0, 48000.0, 0.999), (48000.0, 48000.0, 1.0)] {
            let ring: Ring = Arc::new(ArrayQueue::new(8192)); let mut f = Follow::new(ring.clone(), from / to); let (mut due, mut n, mut cuts, mut big) = (0.0, 0u64, 0, 0); let mut last = 0f32;
            for b in 0..(300.0 * to / 256.0) as usize { due += 256.0 * from / to * drift; while due >= 256.0 { due -= 256.0; for _ in 0..256 { let x = (std::f64::consts::TAU * 440.0 * n as f64 / from).sin() as f32 * 0.5; let _ = ring.push([[x; 2]; 4]); n += 1; } } f.block(); for _ in 0..256 { let y = f.next()[0][0]; if b > 100 { if !f.on { cuts += 1; } if (y - last).abs() > 0.04 { big += 1; } } last = y; } }
            assert_eq!((cuts, big), (0, 0), "{from}->{to}"); assert!(ring.len() < 3000, "retraso {}", ring.len());
        }
    }
}
