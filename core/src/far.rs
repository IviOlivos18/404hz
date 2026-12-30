//! Canciones largas: en memoria solo está descomprimido lo que rodea a cada aguja; el resto queda comprimido y se abre al acercarse.
//! El hilo de sonido nunca espera ni libera memoria: todo son lecturas atómicas.
use crate::{analysis::{self, Wave}, audio::{self, Bank, Flow}};
use std::{cell::{Cell, RefCell}, collections::HashSet, sync::{Arc, Mutex, OnceLock, RwLock, Weak, atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::{Acquire, Relaxed, Release}}}, thread, time::{Duration, Instant}};
use symphonia::core::{codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions}, io::MediaSource, packet::Packet};

/// Muestras por bloque (1,4 s a 48 kHz), bloques en memoria (unos 128 MB) y bloques que caben en el índice (un día entero).
const B: usize = 1 << 16; const SLOTS: usize = 256; const MAX: usize = 1 << 16;
/// Bloques que se preparan por delante y por detrás de la aguja.
const AHEAD: usize = 24; const BEHIND: usize = 8;
/// Paquetes que se dan antes al decodificador para que arranque limpio: el MP3 usa datos de los anteriores.
const WARM: usize = 12;

struct Item { at: i64, n: usize, p: Packet }
/// Lo leído del archivo, sin descomprimir. `end` son las muestras que cubre.
#[derive(Default)]
struct Book { params: Option<AudioCodecParameters>, from: u32, list: Vec<Item>, end: i64, done: bool }

pub struct Far {
    book: RwLock<Book>, to: u32, total: AtomicUsize, done: AtomicBool, born: Instant,
    /// Bloque → sitio + 1 (0: no está), y cuándo se usó por última vez, en ms.
    table: Vec<AtomicU32>, hot: Vec<AtomicU32>, clock: AtomicU32,
    slots: Vec<OnceLock<Box<[AtomicU64]>>>, pins: Mutex<Vec<usize>>,
}
impl Far {
    fn new(to: u32) -> Self {
        let zeros = || (0..MAX).map(|_| AtomicU32::new(0)).collect::<Vec<_>>();
        Self { book: RwLock::default(), to, total: AtomicUsize::new(0), done: AtomicBool::new(false), born: Instant::now(), table: zeros(), hot: zeros(), clock: AtomicU32::new(1), slots: (0..SLOTS).map(|_| OnceLock::new()).collect(), pins: Mutex::default() }
    }
    /// Duración en muestras de salida: calculada al empezar y exacta al terminar de leer.
    pub fn len(&self) -> usize { self.total.load(Relaxed) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// ¿Ya se leyó el archivo entero?
    pub fn done(&self) -> bool { self.done.load(Relaxed) }
    #[inline] pub fn get(&self, k: usize) -> Option<[f32; 2]> {
        let s = self.table.get(k / B)?.load(Acquire); if s == 0 { return None; }
        let v = self.slots[s as usize - 1].get()?[k % B].load(Relaxed); Some([f32::from_bits(v as u32), f32::from_bits((v >> 32) as u32)])
    }
    /// ¿Se puede tocar ese punto? Más allá del final cuenta como listo: ahí hay silencio.
    #[inline] pub fn ready(&self, k: usize) -> bool { k >= self.len() || self.table.get(k / B).is_none_or(|t| t.load(Acquire) != 0) }
    /// La aguja está aquí. Lo llama el hilo de sonido.
    #[inline] pub fn touch(&self, k: usize) { if let Some(h) = self.hot.get(k / B) { h.store(self.clock.load(Relaxed), Relaxed); } }
    /// ¿Hay una aguja esperando más allá de lo leído?
    fn waited(&self, read: usize) -> bool { let now = self.clock.load(Relaxed); self.hot.iter().take(self.len().div_ceil(B).min(MAX)).skip(read / B).any(|h| { let h = h.load(Relaxed); h > 0 && now.saturating_sub(h) < 1500 }) }
    /// Puntos a los que se puede saltar de golpe: cues e inicio del loop.
    pub fn pin(&self, at: impl Iterator<Item = f64>) { let mut p = self.pins.lock().unwrap(); p.clear(); p.extend(at.filter(|x| x.is_finite() && *x >= 0.0).map(|x| x as usize / B)); }
    /// Prepara bloques en su propio hilo mientras alguien tenga la canción.
    pub fn serve(me: &Arc<Self>) {
        let w = Arc::downgrade(me); let mut e = Feeder { read: Reader::default(), bank: None, held: vec![] };
        thread::spawn(move || loop { let Some(f) = w.upgrade() else { return }; let worked = e.step(&f); drop(f); if !worked { thread::sleep(Duration::from_millis(8)); } });
    }
}

/// Descomprime un tramo cualquiera a partir de los paquetes guardados.
#[derive(Default)]
struct Reader { dec: Option<Box<dyn AudioDecoder>>, tmp: Vec<Vec<f32>> }
impl Reader {
    /// `n` muestras del archivo desde `from`; lo que no exista queda en silencio.
    fn read(&mut self, book: &Book, from: i64, n: usize) -> Option<(Vec<f32>, Vec<f32>)> {
        if self.dec.is_none() { self.dec = symphonia::default::get_codecs().make_audio_decoder(book.params.as_ref()?, &AudioDecoderOptions::default()).ok(); }
        let dec = self.dec.as_mut()?; let end = from + n as i64; let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
        let first = book.list.partition_point(|x| x.at + x.n as i64 <= from); dec.reset();
        for (i, x) in book.list.iter().enumerate().skip(first.saturating_sub(WARM)) {
            if x.at >= end { break; } let Ok(b) = dec.decode(&x.p) else { continue }; if i < first { continue; }
            b.copy_to_vecs_planar(&mut self.tmp); let Some(a) = self.tmp.first() else { continue }; let c = self.tmp.get(1).unwrap_or(a);
            let (s, e) = (from.max(x.at), end.min(x.at + a.len() as i64)); if s >= e { continue; }
            let (o, i, n) = ((s - from) as usize, (s - x.at) as usize, (e - s) as usize); l[o..o + n].copy_from_slice(&a[i..i + n]); r[o..o + n].copy_from_slice(&c[i..i + n]);
        }
        Some((l, r))
    }
}

struct Feeder { read: Reader, bank: Option<Bank>, /// Qué bloque hay en cada sitio.
    held: Vec<usize> }
impl Feeder {
    /// Bloques que hacen falta, por orden de urgencia.
    fn wanted(f: &Far, now: u32) -> Vec<usize> {
        let blocks = f.len().div_ceil(B).min(MAX); let mut near: Vec<(u32, usize)> = (0..blocks).filter_map(|b| { let h = f.hot[b].load(Relaxed); (h > 0 && now.saturating_sub(h) < 1500).then_some((now.saturating_sub(h), b)) }).collect();
        near.sort_unstable(); near.truncate(6); let pins = f.pins.lock().unwrap().clone(); let (mut out, mut seen) = (vec![], HashSet::new());
        let mut add = |b: usize| if b < blocks && out.len() < SLOTS - 16 && seen.insert(b) { out.push(b); };
        for (_, b) in &near { add(*b); } for (_, b) in &near { add(b + 1); } for p in &pins { add(*p); } for (_, b) in &near { if *b > 0 { add(b - 1); } } for p in &pins { add(p + 1); }
        for d in 2..=AHEAD { for (_, b) in &near { add(b + d); if d <= BEHIND && *b >= d { add(b - d); } } }
        out
    }
    /// Prepara el bloque más urgente que falte. Devuelve si hizo algo.
    fn step(&mut self, f: &Far) -> bool {
        let now = f.born.elapsed().as_millis() as u32 + 1; f.clock.store(now, Relaxed); let want = Self::wanted(f, now);
        for b in want.iter().copied().filter(|b| f.table[*b].load(Relaxed) == 0) {
            let Some((l, r)) = self.make(f, b) else { continue };
            let s = if self.held.len() < SLOTS { self.held.push(b); self.held.len() - 1 } else {
                let Some(s) = (0..SLOTS).filter(|s| !want.contains(&self.held[*s])).min_by_key(|s| f.hot[self.held[*s]].load(Relaxed)) else { return false };
                f.table[self.held[s]].store(0, Release); self.held[s] = b; s
            };
            let slot = f.slots[s].get_or_init(|| (0..B).map(|_| AtomicU64::new(0)).collect());
            for (o, (x, y)) in slot.iter().zip(l.iter().zip(&r)) { o.store(x.to_bits() as u64 | (y.to_bits() as u64) << 32, Relaxed); }
            f.table[b].store(s as u32 + 1, Release); return true;
        }
        false
    }
    /// Un bloque ya a la frecuencia de salida, o nada si el archivo aún no se ha leído hasta ahí.
    fn make(&mut self, f: &Far, b: usize) -> Option<(Vec<f32>, Vec<f32>)> {
        let book = f.book.read().unwrap(); if book.from == 0 { return None; } let at = b * B;
        if book.from == f.to { if !book.done && book.end < (at + B) as i64 { return None; } return self.read.read(&book, at as i64, B); }
        let k = self.bank.get_or_insert_with(|| Bank::new(book.from, f.to)); let (start, n) = k.span(at, B); let from = start as i64 - k.half as i64;
        if !book.done && book.end < from + n as i64 { return None; } let (x, y) = self.read.read(&book, from, n)?; drop(book);
        let (mut l, mut r) = (vec![0f32; B], vec![0f32; B]); k.run(&x, start, at, &mut l, 1); k.run(&y, start, at, &mut r, 1); Some((l, r))
    }
}

/// Todo lo medido al terminar. Los tiempos van en muestras de salida.
pub struct Sum { pub wave: Wave, pub old: (f64, f64), pub fine: (f64, f64), pub key: String, pub len: usize }
pub enum Step { /// Ya se puede tocar: la canción, su onda hasta ahora y un tempo provisional.
    Head(Arc<Far>, Wave, (f64, f64)), /// La onda, con otro pedazo.
    Look(Wave), Full(Sum) }

/// Lee el archivo poco a poco y va contando lo que encuentra. `secs` es la duración si se sabe; `gentle` deja respirar al equipo; `redo` mide también como antes.
/// Se detiene solo si, tras `Head`, ya nadie tiene la canción.
pub fn open(src: Box<dyn MediaSource>, ext: &str, skip: usize, to: u32, secs: f64, gentle: bool, redo: bool, mut tell: impl FnMut(Step)) -> Result<(), String> {
    // Lo que aún se está bajando empieza con menos: esperar más no la haría sonar mejor.
    let start = if src.is_seekable() { 20.0 } else { 8.0 }; const PART: usize = 1 << 18; let q = to as f64; let first = Arc::new(Far::new(to)); let mut link: (Option<Arc<Far>>, Weak<Far>) = (Some(first.clone()), Arc::downgrade(&first)); drop(first);
    let (mut a, mut b, mut items) = (Vec::<f32>::with_capacity(PART + 8192), Vec::<f32>::with_capacity(PART + 8192), Vec::<Item>::new());
    let mut flows: Option<(Flow, Flow)> = None; let (mut l, mut r) = (Vec::<f32>::new(), Vec::<f32>::new());
    let (mut bands, mut rise) = (analysis::Bands::new(q), analysis::Rise::default()); let (mut from, mut end) = (0u32, 0i64); let guess = Cell::new((secs.max(0.0) * q) as usize); let (mut seen, mut work) = (Instant::now(), Instant::now());
    let params: RefCell<Option<AudioCodecParameters>> = RefCell::new(None);
    // Entrega un trozo: lo anota, lo mide y avisa. Devuelve false si ya no interesa.
    let mut part = |from: u32, end: i64, a: &mut Vec<f32>, b: &mut Vec<f32>, items: &mut Vec<Item>, last: bool| -> bool {
        let Some(f) = link.1.upgrade() else { return false };
        l.clear(); r.clear(); if from == to { l.extend_from_slice(a); r.extend_from_slice(b); } else {
            let (x, y) = flows.get_or_insert_with(|| (Flow::new(from, to), Flow::new(from, to))); x.push(a, &mut l); y.push(b, &mut r); if last { x.finish(&mut l); y.finish(&mut r); }
        }
        a.clear(); b.clear(); bands.push(&l, &r); rise.push(&l, &r); let len = rise.len();
        { let mut k = f.book.write().unwrap(); if k.params.is_none() { k.params = params.borrow_mut().take(); } k.from = from; k.list.append(items); k.end = end; k.done = last; }
        f.total.store(if last { len } else { len.max(guess.get()) }.min(MAX * B), Relaxed); f.done.store(last, Relaxed);
        if link.0.is_some() { if last || len as f64 >= start * q { let w = bands.wave(f.len()); let g = analysis::tempo(&bands.env, q); link.0 = None; tell(Step::Head(f, w, g)); seen = Instant::now(); } }
        else {
            if !last && seen.elapsed() > Duration::from_millis(700) { tell(Step::Look(bands.wave(f.len()))); seen = Instant::now(); } let hurry = f.waited(len); drop(f);
            // Si alguien saltó a un punto que aún no se ha leído, no se descansa hasta llegar.
            // La mitad del tiempo descansa: lo que ya suena tiene preferencia.
            if gentle && !last && !hurry { thread::sleep(work.elapsed().min(Duration::from_millis(400))); }
        }
        work = Instant::now(); true
    };
    let rate = audio::walk(src, ext, skip, |p, n| { *params.borrow_mut() = Some(p.clone()); if let (Some(n), 0) = (n, guess.get()) { let hz = p.sample_rate.unwrap_or(to).max(1); guess.set((n as f64 * q / hz as f64) as usize); } }, |p, sr, x, y, cut| {
        items.push(Item { at: end - cut as i64, n: x.len(), p }); end += (x.len() - cut) as i64; if sr > 0 { from = sr; } a.extend_from_slice(&x[cut..]); b.extend_from_slice(&y[cut..]);
        a.len() < PART || part(from, end, &mut a, &mut b, &mut items, false)
    })?;
    // Con todo leído ya se sabe el tempo de verdad, el tono y la duración exacta.
    if !part(rate, end, &mut a, &mut b, &mut items, true) { return Err(audio::STOPPED.into()); }
    let env = std::mem::take(&mut bands.env); let len = rise.len(); let (t, p) = analysis::tempo(&env, q); let old = if redo { analysis::tempo_old(&env, q) } else { (0.0, 0.0) }; let fine = analysis::refine_rise(&rise.v, len, q, t, p);
    let key = { let Some(f) = link.1.upgrade() else { return Err(audio::STOPPED.into()) }; let k = f.book.read().unwrap(); let mut d = Reader::default(); let name = analysis::key_of(end.max(0) as usize, rate as f64, |o, n| d.read(&k, o as i64, n).unwrap_or_default()); name };
    tell(Step::Full(Sum { wave: bands.wave(len), old, fine, key, len })); Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Una canción que aún se baja se puede tocar con unos segundos, sin esperar al resto, y sus puntos no se mueven al terminar.
    /// HZ404_MP3: un MP3 de unos minutos hecho con ffmpeg.
    #[test] fn una_descarga_suena_antes_de_acabar() {
        let Some(p) = std::env::var_os("HZ404_MP3") else { return }; let whole = std::fs::read(p).unwrap(); let mut data = whole.clone(); let x = data.windows(4).position(|w| w == b"Xing").unwrap(); data[x + 8..x + 16].fill(0); let next = (x + 120..).find(|i| data[*i] == 255 && data[i + 1] == 0xFB).unwrap(); data[x + 129..next].fill(0);
        let tmp = std::env::temp_dir().join(format!("hz404-crece-{}.mp3", std::process::id())); let done = Arc::new(AtomicBool::new(false)); let sent = Arc::new(AtomicUsize::new(0));
        let mut o = std::fs::File::create(&tmp).unwrap(); std::io::Write::write_all(&mut o, &data[..60_000]).unwrap(); let (d, n, all) = (done.clone(), sent.clone(), data.len());
        let w = thread::spawn(move || { for c in data[60_000..].chunks(40_000) { thread::sleep(Duration::from_millis(20)); std::io::Write::write_all(&mut o, c).unwrap(); n.fetch_add(c.len(), Relaxed); } d.store(true, Release); });
        let (src, skip) = audio::growing(&tmp, done).unwrap(); let (mut at, mut keep) = (None, None); open(src, "mp3", skip, 48000, 240.0, false, false, |s| if let Step::Head(f, ..) = s { at = Some(sent.load(Relaxed)); keep = Some(f); }).unwrap(); w.join().unwrap(); let _ = std::fs::remove_file(&tmp);
        let at = at.unwrap(); eprintln!("empieza con {at} de {all}"); assert!(at < all / 8, "{at} de {all}");
        let f = keep.unwrap(); let (l, _) = audio::open(whole, "mp3", 48000).unwrap(); let k = f.book.read().unwrap(); let (g, _) = Reader::default().read(&k, 480_000, 4096).unwrap(); let e: f32 = g.iter().zip(&l[480_000..]).map(|(a, b)| (a - b).abs()).sum::<f32>() / 4096.0; assert!(e < 1e-3, "corrida: {e}");
    }
}
