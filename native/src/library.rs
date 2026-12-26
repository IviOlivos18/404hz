//! Biblioteca: carpetas del equipo, análisis en segundo plano y datos guardados. Los tiempos van en segundos.
use crate::dsp::Pcm;
use hz404_core::{analysis::{self, Wave}, audio};
use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "android"))]
use std::collections::HashMap;
use std::{collections::VecDeque, fs, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex, mpsc::{Receiver, Sender, channel}}, thread};

#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Track { pub path: PathBuf, pub title: String, pub artist: String, pub bpm: f64, pub first: f64, pub key: String, pub dur: f64, pub cues: [Option<f64>; 8], pub lists: Vec<String>, pub size: u64, pub bad: bool, pub added: u64, /// Con qué método se midió el tempo.
    pub grid: u8 }
#[derive(Serialize, Deserialize)]
#[serde(default)]
#[cfg(not(target_os = "android"))]
pub struct Store { pub tracks: HashMap<PathBuf, Track>, pub lists: Vec<String>, pub pins: Vec<PathBuf>, pub tints: HashMap<PathBuf, usize>, pub dj: String, pub device: Option<String>, pub cue_mode: u8, pub staged: Vec<PathBuf>, pub queue: Vec<PathBuf>, pub events: Vec<crate::app::Event>, pub midi: HashMap<String, crate::midi::Own>, pub theme: usize, pub own: [Option<[u8; 3]>; 4], pub view: usize, pub off: [u8; 3], pub smart: Vec<String>, pub roots: Vec<PathBuf>, pub start_reset: bool, pub got: Vec<String>, pub pack: usize, pub karaoke: Vec<crate::app::Singer>, pub wave: u8, pub wave_h: u8, pub keymap: usize, pub keys: [HashMap<String, String>; 2], pub yt_mp4: bool, pub yt_free: bool, pub no_hello: bool, pub hits: [Option<[u8; 3]>; 3], pub no_marks: bool, pub routes: Vec<crate::output::Route>, pub asked: Vec<String>, /// Clave del mando: la misma siempre, para que el teléfono vuelva a entrar solo.
    /// Vídeo elegido para una canción que no lo trae.
    pub clips: HashMap<PathBuf, PathBuf>, pub own_fx: Vec<OwnFx>, /// Sonidos propios en los pads: banco × 8 + pad.
    pub sounds: HashMap<usize, PathBuf>, /// Efectos puestos en el vídeo y su fuerza.
    pub vfx: [(Option<String>, f32); 3], /// Dibujo que acompaña a la música, y si va también encima de los vídeos.
    pub visual: String, pub over: bool, pub vtrans: u8, pub no_twin: bool, pub phone_key: String, pub phone_on: bool }
#[cfg(not(target_os = "android"))]
static SAVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(not(target_os = "android"))]
use std::sync::atomic::Ordering::Relaxed;
#[cfg(not(target_os = "android"))]
impl Default for Store { fn default() -> Self { Self { tracks: HashMap::new(), lists: vec![], pins: vec![], tints: HashMap::new(), dj: String::new(), device: None, cue_mode: 0, staged: vec![], queue: vec![], events: vec![], clips: HashMap::new(), own_fx: vec![], sounds: HashMap::new(), vfx: [const { (None, 0.6) }; 3], visual: crate::screen::SHOW[0].0.into(), over: false, vtrans: 0, no_twin: false, phone_key: String::new(), phone_on: false, midi: HashMap::new(), theme: 0, own: [None; 4], view: 0, off: crate::app::VIEWS.map(|v| v.1), smart: vec![], roots: vec![], start_reset: false, got: vec![], pack: 0, karaoke: vec![], wave: 1, wave_h: 0, keymap: 0, keys: Default::default(), yt_mp4: false, yt_free: false, no_hello: false, hits: [None; 3], no_marks: false, routes: vec![], asked: vec![] } } }
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
#[cfg(not(target_os = "android"))]
impl Store {
    pub fn file() -> PathBuf { std::env::var_os("HZ404_DATA").map(PathBuf::from).unwrap_or_else(|| dirs::data_dir().unwrap_or_default().join("404hz-nativa")).join("biblioteca.json") }
    /// Un archivo dañado se aparta, no se pisa.
    pub fn open() -> Self { let f = Self::file(); let Ok(b) = fs::read(&f) else { return Self { routes: crate::output::preset(0, None), ..Self::default() } }; let mut s: Self = serde_json::from_slice(&b).unwrap_or_else(|e| { eprintln!("biblioteca dañada: {e}"); let _ = fs::rename(&f, f.with_extension("dañada.json")); Self::default() }); if s.routes.is_empty() { s.routes = crate::output::preset(s.cue_mode, s.device.clone()); /* Versión anterior: estrena la onda por colores. */ if s.wave == 0 { s.wave = 1; } } s }
    pub fn save(&self) -> std::io::Result<()> { Self::write(SAVES.fetch_add(1, Relaxed) + 1, serde_json::to_vec(self)?) }
    /// Guarda sin hacer esperar a la ventana: el disco trabaja en otro hilo.
    pub fn save_soon(&self) -> std::io::Result<()> { let b = serde_json::to_vec(self)?; let n = SAVES.fetch_add(1, Relaxed) + 1; thread::spawn(move || if let Err(e) = Self::write(n, b) { eprintln!("no se pudo guardar la biblioteca: {e}"); }); Ok(()) }
    /// Nunca pisa algo más nuevo con algo más viejo.
    fn write(n: u64, b: Vec<u8>) -> std::io::Result<()> { static LAST: Mutex<u64> = Mutex::new(0); let mut last = LAST.lock().unwrap(); if n < *last { return Ok(()); } let f = Self::file(); fs::create_dir_all(f.parent().unwrap())?; let t = f.with_extension("tmp"); fs::write(&t, b)?; fs::rename(t, f)?; *last = n; Ok(()) }
}

pub const EXT: [&str; 9] = ["mp3", "flac", "wav", "ogg", "aif", "aiff", "m4a", "mp4", "aac"];
pub fn is_audio(p: &Path) -> bool { p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXT.contains(&e.to_ascii_lowercase().as_str())) || is_extra(p) }
/// Efecto que añade el usuario: una combinación de otros, de vídeo o de sonido, o un archivo GLSL.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnFx { pub name: String, pub sound: bool, pub video: Vec<(String, f32)>, pub audio: Vec<(crate::dsp::FxKind, f32)>, pub glsl: String }
/// Formatos que abre el complemento de vídeo (ffmpeg).
pub const EXTRA: [&str; 14] = ["wmv", "wma", "wmp", "asf", "webm", "mkv", "avi", "mov", "m4v", "opus", "mpg", "mpeg", "flv", "3gp"];
pub fn is_extra(p: &Path) -> bool { cfg!(not(target_os = "android")) && p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTRA.contains(&e.to_ascii_lowercase().as_str())) }
pub fn is_video(p: &Path) -> bool { p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) || is_extra(p) && p.extension().is_some_and(|e| !["wma", "opus"].iter().any(|x| e.eq_ignore_ascii_case(x))) }
/// Una pista a partir de su archivo, sin abrirlo.
pub fn track(p: &Path) -> Track { let base = p.file_stem().unwrap_or_default().to_string_lossy().into_owned(); let (artist, title) = base.split_once(" - ").map(|(a, t)| (a.to_string(), t.to_string())).unwrap_or((String::new(), base)); Track { size: fs::metadata(p).map_or(0, |m| m.len()), path: p.into(), title, artist, ..Default::default() } }
/// Carpetas y pistas de una carpeta, por orden alfabético.
pub fn list(dir: &Path) -> (Vec<PathBuf>, Vec<Track>) { let (mut d, mut f) = (vec![], vec![]); walk(dir, |a, b| { d.extend(a); f.extend(b); true }); let k = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase(); d.sort_by_cached_key(|p| k(p)); f.sort_by_cached_key(|t| k(&t.path)); (d, f) }
/// Va entregando lo que encuentra cada cuarto de segundo: un disco lento o enorme enseña lo primero enseguida. Para si `each` devuelve falso.
pub fn walk(dir: &Path, mut each: impl FnMut(Vec<PathBuf>, Vec<Track>) -> bool) {
    let (mut d, mut f) = (vec![], vec![]); let mut t = std::time::Instant::now();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with('.') { continue; } let p = e.path(); let folder = e.file_type().is_ok_and(|k| k.is_dir() || k.is_symlink() && p.is_dir());
        if folder { d.push(p); } else if is_audio(&p) { f.push(track(&p)); }
        if t.elapsed() > std::time::Duration::from_millis(250) { if !each(std::mem::take(&mut d), std::mem::take(&mut f)) { return; } t = std::time::Instant::now(); }
    }
    each(d, f);
}

pub struct Loaded { pub deck: usize, pub ticket: u64, pub track: Track, pub pcm: Arc<Pcm>, pub wave: Arc<Wave> }
pub enum Event { Loaded(Box<Loaded>), Failed(usize, u64, PathBuf, String), Scanned(Track) }
#[derive(Default)]
struct Jobs { load: VecDeque<(usize, u64, Track)>, warm: Option<Track>, scan: VecDeque<Track>, closed: bool }
pub struct Workers { jobs: Arc<(Mutex<Jobs>, Condvar)>, pub events: Receiver<Event> }

/// Rejilla medida, y la que habría dado una versión anterior si la canción viene de una.
#[derive(Clone, Copy)]
struct Grid { rough: (f64, f64), fine: (f64, f64) }
impl Grid { /// Respeta el tempo puesto a mano; lo medido por una versión anterior se afina.
    fn put(&self, t: &mut Track) { let old = t.grid < 2 && (t.bpm - self.rough.0).abs() < 1e-6 && (t.first - self.rough.1).abs() < 1e-6; if t.bpm <= 0.0 || old { (t.bpm, t.first) = self.fine; } t.grid = 2; } }

/// El sonido de un archivo, a la frecuencia de la salida.
pub fn sound(p: &Path, sr: u32) -> Result<(Vec<f32>, Vec<f32>), String> {
    let own = || { let data = fs::read(p).map_err(|e| e.to_string())?; let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase(); let (l, r, from) = audio::decode(data, &ext)?;
        Ok::<_, String>(thread::scope(|s| { let a = s.spawn(|| audio::resample(&l, from, sr)); let b = audio::resample(&r, from, sr); (a.join().unwrap(), b) })) };
    // Lo que el motor propio no abra (WMV, WMA, WEBM, AC-3…) se intenta con el complemento de vídeo.
    #[cfg(not(target_os = "android"))] let (l, r) = if is_extra(p) { crate::film::sound(p, sr)? } else { own().or_else(|e| crate::film::sound(p, sr).map_err(|_| e))? };
    #[cfg(target_os = "android")] let (l, r) = own()?;
    Ok((l, r))
}
fn read(t: &Track, sr: u32) -> Result<(Pcm, Wave, Grid, String), String> {
    let (l, r) = sound(&t.path, sr)?; let redo = t.grid < 2 && t.bpm > 0.0;
    let q = sr as f64;
    let (wave, grid, key) = thread::scope(|s| { let k = s.spawn(|| analysis::key(&l, &r, q)); let (w, env) = analysis::bands(&l, &r, q); let (b, f) = analysis::tempo(&env, q); let (ob, of) = if redo { analysis::tempo_old(&env, q) } else { (0.0, 0.0) }; let (b2, f2) = analysis::refine(&l, &r, q, b, f); (w, Grid { rough: (ob, of / q), fine: (b2, f2 / q) }, k.join().unwrap()) });
    Ok((Pcm { l, r }, wave, grid, key))
}
fn fill(t: &mut Track, grid: Grid, key: String, dur: f64) {
    grid.put(t); t.key = key; t.dur = dur; t.bad = false;
    let (title, artist) = audio::tags(&t.path); if let Some(x) = title { t.title = x; } if let Some(x) = artist { t.artist = x; }
}
impl Workers {
    pub fn new(sr: u32, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let jobs: Arc<(Mutex<Jobs>, Condvar)> = Default::default(); let (tx, events) = channel::<Event>(); let wake = Arc::new(wake);
        // Un hilo para los platos, con las últimas pistas en memoria; otro, sin prisa, para medir carpetas.
        let (j, t, w) = (jobs.clone(), tx.clone(), wake.clone()); thread::spawn(move || Self::decks(j, t, sr, w));
        let (j, w) = (jobs.clone(), wake); thread::spawn(move || Self::scan(j, tx, sr, w)); Self { jobs, events }
    }
    fn decks(jobs: Arc<(Mutex<Jobs>, Condvar)>, tx: Sender<Event>, sr: u32, wake: Arc<impl Fn()>) {
        let mut cache: VecDeque<(PathBuf, u64, Track, Arc<Pcm>, Arc<Wave>, Grid)> = VecDeque::new();
        loop {
            let (goal, track) = { let mut q = jobs.0.lock().unwrap(); loop { if q.closed { return; } if let Some((d, n, t)) = q.load.pop_front() { break (Some((d, n)), t); } if let Some(t) = q.warm.take() { break (None, t); } q = jobs.1.wait(q).unwrap(); } };
            let mut hit = cache.iter().position(|c| c.0 == track.path && c.1 == track.size).and_then(|i| cache.remove(i));
            if hit.is_none() { match read(&track, sr) {
                Ok((pcm, wave, grid, key)) => { let mut t = track.clone(); fill(&mut t, grid, key, pcm.l.len() as f64 / sr as f64); hit = Some((track.path.clone(), track.size, t, Arc::new(pcm), Arc::new(wave), grid)); }
                Err(e) => { if let Some((d, n)) = goal { let _ = tx.send(Event::Failed(d, n, track.path.clone(), e)); wake(); } continue; }
            } }
            let c = hit.unwrap();
            if let Some((deck, ticket)) = goal { let mut t = track; c.5.put(&mut t); t.title = c.2.title.clone(); t.artist = c.2.artist.clone(); t.key = c.2.key.clone(); t.dur = c.2.dur; t.bad = false; let _ = tx.send(Event::Loaded(Box::new(Loaded { deck, ticket, track: t, pcm: c.3.clone(), wave: c.4.clone() }))); wake(); }
            let budget = if cfg!(target_os = "android") { 12_000_000 } else { 40_000_000 };
            cache.push_front(c); while cache.len() > 1 && cache.iter().map(|c| c.3.l.len()).sum::<usize>() > budget { cache.pop_back(); }
        }
    }
    fn scan(jobs: Arc<(Mutex<Jobs>, Condvar)>, tx: Sender<Event>, sr: u32, wake: Arc<impl Fn()>) {
        loop {
            let mut t = { let mut q = jobs.0.lock().unwrap(); loop { if q.closed { return; } if q.load.is_empty() && let Some(t) = q.scan.pop_front() { break t; } q = jobs.1.wait(q).unwrap(); } };
            match read(&t, sr) { Ok((p, _, grid, key)) => fill(&mut t, grid, key, p.l.len() as f64 / sr as f64), Err(_) => t.bad = true }
            if tx.send(Event::Scanned(t)).is_err() { return; } wake();
        }
    }
    fn put(&self, f: impl FnOnce(&mut Jobs)) { f(&mut self.jobs.0.lock().unwrap()); self.jobs.1.notify_all(); }
    pub fn load(&self, deck: usize, ticket: u64, t: Track) { self.put(|j| { j.load.retain(|x| x.0 != deck); j.load.push_back((deck, ticket, t)); }); }
    /// Va abriendo la pista elegida, para que al cargarla ya esté.
    pub fn warm(&self, t: Track) { self.put(|j| j.warm = Some(t)); }
    pub fn scan_all(&self, l: Vec<Track>) { self.put(|j| j.scan = l.into()); }
    pub fn pending(&self) -> usize { self.jobs.0.lock().unwrap().scan.len() }
}
impl Drop for Workers { fn drop(&mut self) { self.put(|jobs| jobs.closed = true); } }

fn flat(s: &str) -> String { s.to_lowercase().chars().map(|c| match c { 'á' | 'à' | 'ä' | 'â' => 'a', 'é' | 'è' | 'ë' | 'ê' => 'e', 'í' | 'ì' | 'ï' | 'î' => 'i', 'ó' | 'ò' | 'ö' | 'ô' => 'o', 'ú' | 'ù' | 'ü' | 'û' => 'u', 'ñ' => 'n', '♯' => '#', '♭' => 'b', c => c }).collect() }
/// Palabras de la búsqueda; las comillas mantienen juntas varias.
fn words(q: &str) -> Vec<String> { let (mut v, mut w, mut quoted) = (vec![], String::new(), false); for c in flat(q).chars() { match c { '"' => quoted = !quoted, c if c.is_whitespace() && !quoted => if !w.is_empty() { v.push(std::mem::take(&mut w)) }, c => w.push(c) } } if !w.is_empty() { v.push(w); } v }
/// Texto libre más filtros `bpm:120-128`, `bpm:>120`, `tono:mim`, `artista:` y `titulo:`.
pub fn matches(t: &Track, q: &str) -> bool {
    if q.trim().is_empty() { return true; } let (title, artist, key) = (flat(&t.title), flat(&t.artist), flat(&t.key)); let file = flat(&t.path.file_stem().unwrap_or_default().to_string_lossy());
    words(q).iter().all(|w| match w.split_once(':') {
        Some(("bpm", v)) => { let f = |s: &str| s.parse::<f64>().ok(); let (a, b) = if let Some(x) = v.strip_prefix('>') { (f(x), Some(1e9)) } else if let Some(x) = v.strip_prefix('<') { (Some(1.0), f(x)) } else if let Some((a, b)) = v.split_once('-') { (f(a), f(b).or(Some(1e9))) } else { (f(v).map(|x| x - 1.0), f(v).map(|x| x + 1.0)) }; match (a, b) { (Some(a), Some(b)) => t.bpm >= a && t.bpm <= b + 0.05, _ => true } }
        Some(("tono", v)) => v.is_empty() || key == v, Some(("artista", v)) => artist.contains(v), Some(("titulo", v)) => title.contains(v), _ => [&title, &artist, &key, &file].iter().any(|s| s.contains(w.as_str())),
    })
}
fn wheel(k: &str) -> Option<(i32, bool)> { let k = flat(k); let minor = k.ends_with('m'); let n = ["do", "do#", "re", "mib", "mi", "fa", "fa#", "sol", "lab", "la", "sib", "si"].iter().position(|x| *x == k.strip_suffix('m').unwrap_or(&k))? as i32; Some((((n + if minor { 3 } else { 0 }) * 7).rem_euclid(12), minor)) }
/// Tonos vecinos en el círculo de quintas.
pub fn keys_match(a: &str, b: &str) -> bool { let (Some(x), Some(y)) = (wheel(a), wheel(b)) else { return false }; let d = (x.0 - y.0).rem_euclid(12); d == 0 || x.1 == y.1 && (d == 1 || d == 11) }
/// Diferencia de tempo contando mitad y doble: 0 es igual.
pub fn tempo_gap(a: f64, b: f64) -> f64 { if a > 0.0 && b > 0.0 { [0.5, 1.0, 2.0].iter().map(|k| (a * k / b - 1.0).abs()).fold(9.0, f64::min) } else { 1.0 } }

#[cfg(test)]
mod tests {
    use super::*; use std::time::{Duration, Instant};
    #[test] fn harmony() { for (a, b, ok) in [("La", "Fa#m", true), ("Do", "Sol", true), ("Do", "Fa#", false), ("Lam", "Do", true), ("Lam", "Mim", true)] { assert_eq!(keys_match(a, b), ok, "{a} {b}"); } assert!(tempo_gap(70.0, 140.0) < 0.01); }
    #[test] fn search_filters() { let t = Track { path: "/m/Ana - Larga.mp3".into(), title: "Túnel nueve".into(), artist: "Ana".into(), bpm: 128.0, key: "Fam".into(), ..Default::default() }; for (q, ok) in [("tunel", true), ("bpm:120-130", true), ("bpm:128", true), ("bpm:90-100", false), ("tono:fam ana", true), ("artista:leo", false), ("larga", true), ("bpm:>120", true), ("bpm:<120", false), ("\"tunel nueve\"", true), ("\"nueve tunel\"", false), ("", true)] { assert_eq!(matches(&t, q), ok, "{q}"); } }
    /// Necesita los archivos de prueba en HZ404_FMT.
    #[test] fn opens_every_format() {
        let Some(dir) = std::env::var_os("HZ404_FMT") else { return }; let (_, l) = list(Path::new(&dir)); assert!(l.len() >= 9); let w = Workers::new(48000, || {}); let n = l.len(); w.scan_all(l.clone());
        for _ in 0..n { let Event::Scanned(t) = w.events.recv_timeout(Duration::from_secs(20)).unwrap() else { panic!() }; println!("{:<14} BPM {} tono {} dur {:.2} inicio {:.0} mal {}", t.path.file_name().unwrap().to_string_lossy(), t.bpm, t.key, t.dur, t.first * 48000.0, t.bad); assert!(!t.bad && t.bpm == 140.0); }
        let t0 = Instant::now(); w.load(0, 1, l[0].clone()); assert!(matches!(w.events.recv_timeout(Duration::from_secs(9)).unwrap(), Event::Loaded(_))); let a = t0.elapsed(); let t0 = Instant::now(); w.load(1, 2, l[0].clone()); w.events.recv_timeout(Duration::from_secs(9)).unwrap(); println!("cargar {a:?}, repetir {:?}", t0.elapsed());
        if let Some(f) = std::env::var_os("HZ404_LONG") { let t = Track { path: f.into(), ..Default::default() }; let t0 = Instant::now(); w.load(0, 3, t); w.events.recv_timeout(Duration::from_secs(9)).unwrap(); println!("MP3 de 5 minutos, de disco a plato: {:?}", t0.elapsed()); }
    }
}
