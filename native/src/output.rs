//! Salidas de sonido: qué señal va a qué canales de qué tarjeta. También graba a WAV.
use crate::{dsp::S, mixer::{Mixer, Shared}};
use cpal::{FromSample, SampleFormat, SizedSample, traits::{DeviceTrait, HostTrait, StreamTrait}};
use crossbeam_queue::ArrayQueue;
use serde::{Deserialize, Serialize};
use std::{io::{Seek, SeekFrom, Write}, path::PathBuf, sync::{Arc, atomic::{AtomicU8, Ordering::Relaxed}}, time::Duration};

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
impl Route { fn needs(&self) -> u16 { if self.to >= MONO { (self.to - MONO) as u16 + 1 } else { self.to as u16 * 2 + 2 } } }
/// El reparto de las versiones anteriores, que solo guardaban tarjeta y modo.
pub fn preset(mode: u8, card: Option<String>) -> Vec<Route> {
    let l: &[(u8, u8)] = match mode { 1 => &[(MASTER, 0), (CUE, 1)], 2 => &[(MASTER, MONO), (CUE, MONO + 1)], 3 => &[(DECK_A, 0), (DECK_A + 1, 1)], _ => &[(MASTER, 0)] };
    l.iter().map(|(s, t)| Route { src: *s, card: card.clone(), to: *t }).collect()
}
pub fn to_name(to: u8) -> String { if to >= MONO { format!("Solo {}", to - MONO + 1) } else { format!("{} y {}", to * 2 + 1, to * 2 + 2) } }

type Frame = [S; 4];
type Ring = Arc<ArrayQueue<Frame>>;
enum Plan { Phone(Mode), Fixed(Vec<(u8, u8)>) }

/// Tarjetas con sus canales. ALSA repite nombres: cuenta la entrada con más canales.
pub fn cards() -> Vec<(String, u16)> {
    let mut v: Vec<(String, u16)> = vec![]; for d in cpal::default_host().output_devices().into_iter().flatten() { let Ok(n) = d.description().map(|x| x.name().to_string()) else { continue }; /* ALSA mezcla las tarjetas con piezas internas suyas, que no son salidas. */ if cfg!(target_os = "linux") && d.description().is_ok_and(|x| x.driver().is_some_and(|s| !s.contains("CARD="))) { continue; } let c = d.default_output_config().map_or(0, |c| c.channels()); match v.iter_mut().find(|x| x.0 == n) { Some(x) => x.1 = x.1.max(c), None => v.push((n, c)) } } v
}
/// La tarjeta de 4 canales del propio controlador, si la tiene. Los nombres son «Studio 2A, USB Audio» o «Altavoces (Studio 2A)».
pub fn card_of(controller: &str) -> Option<String> {
    let base = controller.to_lowercase().replace(" midi", ""); let base = base.trim(); if base.len() < 4 { return None; } cards().into_iter().find(|(n, c)| *c >= 4 && n.to_lowercase().contains(base)).map(|x| x.0)
}

fn put<T: SizedSample + FromSample<f32>>(f: &mut [T], s: &Frame, plan: &[(u8, u8)]) {
    let ch = f.len(); let mut v = [0f32; 32];
    for &(src, to) in plan { let x = s[src as usize & 3]; let mono = (x[0] + x[1]) * 0.5; if to >= MONO { if let Some(o) = v.get_mut((to - MONO) as usize) { *o += mono; } } else if ch == 1 { if to == 0 { v[0] += mono; } } else { let c = to as usize * 2; for k in 0..2 { if let Some(o) = v.get_mut(c + k) { *o += x[k]; } } } }
    for (i, o) in f.iter_mut().enumerate() { *o = T::from_sample(v.get(i).copied().unwrap_or(0.0).clamp(-1.0, 1.0)); }
}
/// La tarjeta principal marca el ritmo: mezcla y reparte a las demás.
fn main_stream<T: SizedSample + FromSample<f32>>(dev: &cpal::Device, cfg: cpal::StreamConfig, sh: Arc<Shared>, plan: Plan, rings: Vec<Ring>) -> Result<cpal::Stream, String> {
    let ch = cfg.channels as usize; let mut mixer = Mixer::new(cfg.sample_rate as f64, sh); let (mut a, mut b) = (vec![[0f32; 2]; 1024], vec![[0f32; 2]; 1024]);
    dev.build_output_stream(cfg, move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let plan: &[(u8, u8)] = match &plan { Plan::Fixed(p) => p, Plan::Phone(m) => match m.load(Relaxed) { 1 => &[(MASTER, 0), (CUE, 1)], 2 => &[(MASTER, MONO), (CUE, MONO + 1)], _ => &[(MASTER, 0)] } };
        for part in data.chunks_mut(1024 * ch) {
            let n = part.len() / ch; mixer.process(&mut a[..n], &mut b[..n]);
            for (i, f) in part.chunks_mut(ch).enumerate() { let s = [a[i], b[i], mixer.tap[0][i], mixer.tap[1][i]]; put(f, &s, plan); for r in &rings { let _ = r.push(s); } }
        }
    }, |e| eprintln!("sonido: {e}"), None).map_err(|e| e.to_string())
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
        let t = self.frac as f32; let mut o = [[0.0; 2]; 4]; for (s, o) in o.iter_mut().enumerate() { for (k, o) in o.iter_mut().enumerate() { let [a, b, c, d] = self.h.map(|f| f[s][k]); *o = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a))); } } o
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
fn start(dev: &cpal::Device, want: Option<u16>, make: &dyn Fn(&cpal::Device, cpal::StreamConfig, SampleFormat) -> Result<cpal::Stream, String>) -> Result<Opened, String> {
    let def = dev.default_output_config().map_err(|e| e.to_string())?; let sr = def.sample_rate(); let want = want.unwrap_or(1).max(def.channels().clamp(1, 2));
    let list: Vec<_> = dev.supported_output_configs().map_err(|e| e.to_string())?.filter(|c| c.min_sample_rate() <= sr && c.max_sample_rate() >= sr).collect();
    let rank = |f: SampleFormat| match f { SampleFormat::F32 => 0, SampleFormat::I32 => 1, SampleFormat::I16 => 2, _ => 9 };
    let Some(pick) = list.iter().filter(|c| c.channels() >= want && rank(c.sample_format()) < 9).min_by_key(|c| (c.channels(), rank(c.sample_format()))) else { return Err(if want > 2 { format!("esta tarjeta no tiene {want} canales") } else { "esta salida no ofrece un formato conocido".into() }) };
    let name = dev.description().map(|d| d.name().to_string()).unwrap_or_default(); let mut last = String::new();
    // Bloques cortos para que responda al tacto; si la tarjeta no los admite, los que ella prefiera.
    for size in [cpal::BufferSize::Fixed(256), cpal::BufferSize::Fixed(512), cpal::BufferSize::Default] {
        let cfg = cpal::StreamConfig { channels: pick.channels(), sample_rate: sr, buffer_size: size };
        match make(dev, cfg, pick.sample_format()).and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) { Ok(stream) => return Ok(Opened { stream, sr: sr as f64, channels: pick.channels(), name, latency_ms: if let cpal::BufferSize::Fixed(n) = size { n as f64 / sr as f64 * 1000.0 } else { 0.0 } }), Err(e) => last = e }
    }
    Err(last)
}
fn first(name: Option<&str>, want: Option<u16>, make: &dyn Fn(&cpal::Device, cpal::StreamConfig, SampleFormat) -> Result<cpal::Stream, String>) -> Result<Opened, String> { let mut last = String::new(); for d in find(name, want.unwrap_or(2))? { match start(&d, want, make) { Ok(o) => return Ok(o), Err(e) => last = e } } Err(last) }

/// Salida del móvil: una tarjeta y el reparto de `mode`, que puede cambiar en marcha.
pub fn open(name: Option<&str>, mode: Mode, sh: Arc<Shared>) -> Result<Output, String> {
    let o = first(name, (mode.load(Relaxed) == 1).then_some(4), &|d, c, f| { let p = Plan::Phone(mode.clone()); match f { SampleFormat::F32 => main_stream::<f32>(d, c, sh.clone(), p, vec![]), SampleFormat::I32 => main_stream::<i32>(d, c, sh.clone(), p, vec![]), _ => main_stream::<i16>(d, c, sh.clone(), p, vec![]) } })?;
    Ok(Output { _streams: vec![o.stream], sr: o.sr, channels: o.channels, name: o.name, latency_ms: o.latency_ms, warn: String::new() })
}
/// Abre todas las tarjetas de la tabla. Manda la del Master; si una secundaria falla se avisa en `warn` y el resto suena.
#[cfg(not(target_os = "android"))]
pub fn open_routes(l: &[Route], sh: Arc<Shared>) -> Result<Output, String> {
    let main = l.iter().find(|r| r.src == MASTER).or(l.first()).ok_or("la tabla de sonido está vacía")?.card.clone(); let mut side: Vec<Option<String>> = vec![]; for r in l { if r.card != main && !side.contains(&r.card) { side.push(r.card.clone()); } }
    let plan = |c: &Option<String>| l.iter().filter(|r| r.card == *c).map(|r| (r.src, r.to)).collect::<Vec<_>>(); let need = |c: &Option<String>| l.iter().filter(|r| r.card == *c).map(Route::needs).max();
    let rings: Vec<Ring> = side.iter().map(|_| Arc::new(ArrayQueue::new(8192))).collect();
    let o = first(main.as_deref(), need(&main), &|d, c, f| { let p = Plan::Fixed(plan(&main)); match f { SampleFormat::F32 => main_stream::<f32>(d, c, sh.clone(), p, rings.clone()), SampleFormat::I32 => main_stream::<i32>(d, c, sh.clone(), p, rings.clone()), _ => main_stream::<i16>(d, c, sh.clone(), p, rings.clone()) } })?;
    let mut out = Output { _streams: vec![o.stream], sr: o.sr, channels: o.channels, name: o.name, latency_ms: o.latency_ms, warn: String::new() };
    for (card, ring) in side.iter().zip(&rings) {
        match first(card.as_deref(), need(card), &|d, c, f| match f { SampleFormat::F32 => side_stream::<f32>(d, c, plan(card), ring.clone(), o.sr), SampleFormat::I32 => side_stream::<i32>(d, c, plan(card), ring.clone(), o.sr), _ => side_stream::<i16>(d, c, plan(card), ring.clone(), o.sr) }) { Ok(o) => out._streams.push(o.stream), Err(e) => out.warn = format!("{} no se pudo abrir: {e}", card.as_deref().unwrap_or("La salida del sistema")) }
    } Ok(out)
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
