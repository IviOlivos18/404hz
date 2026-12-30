//! Abre un archivo de audio en memoria y lo lleva a la frecuencia de la tarjeta.
//! Sin AAC/MP4 a propósito: Symphonia no recorta el arranque del códec y movería 23 ms los cues ya guardados. Esos los abre Chromium.
use crate::analysis::threads;
use std::{f64::consts::PI, io::{Cursor, Read, Seek, SeekFrom}, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread};
pub use symphonia::core::io::MediaSource;
use symphonia::core::{codecs::audio::{AudioCodecParameters, AudioDecoderOptions}, errors::Error, formats::{probe::Hint, FormatOptions, TrackType}, io::MediaSourceStream, meta::MetadataOptions, packet::Packet};

/// Muestras de arranque que un MP4 manda saltar (caja `elst` de la pista de sonido).
fn edit_start(d: &[u8]) -> usize {
    if d.len() < 12 || &d[4..8] != b"ftyp" { return 0; }
    fn boxes(d: &[u8]) -> Vec<(&[u8], &[u8])> {
        let (mut v, mut i) = (vec![], 0usize);
        while i + 8 <= d.len() {
            let mut n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize; let mut h = 8;
            if n == 1 && i + 16 <= d.len() { n = u64::from_be_bytes(d[i + 8..i + 16].try_into().unwrap()) as usize; h = 16; }
            if n == 0 { n = d.len() - i; }
            let Some(end) = i.checked_add(n).filter(|e| n >= h && *e <= d.len()) else { break };
            v.push((&d[i + 4..i + 8], &d[i + h..end])); i = end;
        }
        v
    }
    let find = |d, k: &[u8]| boxes(d).into_iter().find(|b| b.0 == k).map(|b| b.1);
    let Some(moov) = find(d, b"moov") else { return 0 };
    for (_, trak) in boxes(moov).into_iter().filter(|b| b.0 == b"trak") {
        let sound = find(trak, b"mdia").and_then(|m| find(m, b"hdlr")).is_some_and(|h| h.get(8..12) == Some(b"soun"));
        if !sound { continue; }
        let Some(e) = find(trak, b"edts").and_then(|e| find(e, b"elst")) else { return 0 };
        let t = if e.first() == Some(&1) { e.get(16..24).map(|b| i64::from_be_bytes(b.try_into().unwrap())) } else { e.get(12..16).map(|b| i32::from_be_bytes(b.try_into().unwrap()) as i64) };
        return t.unwrap_or(0).clamp(0, 20000) as usize;
    }
    0
}

pub fn decode(data: Vec<u8>, ext: &str) -> Result<(Vec<f32>, Vec<f32>, u32), String> {
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let sr = parts(data, ext, |_, a, b| { l.extend_from_slice(a); r.extend_from_slice(b); })?;
    Ok((l, r, sr))
}

/// Abre el archivo ya a la frecuencia pedida, por trozos: una mezcla de dos horas no llega a estar dos veces en memoria.
pub fn open(data: Vec<u8>, ext: &str, to: u32) -> Result<(Vec<f32>, Vec<f32>), String> {
    const PART: usize = 1 << 20;
    let (mut l, mut r) = (Vec::new(), Vec::new()); let (mut a, mut b) = (Vec::with_capacity(PART + 8192), Vec::with_capacity(PART + 8192));
    let mut flows: Option<(Flow, Flow)> = None;
    let from = parts(data, ext, |from, x, y| {
        if from == to { l.extend_from_slice(x); r.extend_from_slice(y); return; }
        a.extend_from_slice(x); b.extend_from_slice(y); if a.len() < PART { return; }
        let (fl, fr) = flows.get_or_insert_with(|| (Flow::new(from, to), Flow::new(from, to)));
        fl.push(&a, &mut l); fr.push(&b, &mut r); a.clear(); b.clear();
    })?;
    if from != to {
        let (mut fl, mut fr) = flows.unwrap_or_else(|| (Flow::new(from, to), Flow::new(from, to)));
        fl.push(&a, &mut l); fr.push(&b, &mut r); fl.finish(&mut l); fr.finish(&mut r);
    }
    Ok((l, r))
}

/// Cabecera de un MP4 (`ftyp` y `moov`) sin leer la imagen: hay vídeos de varios gigas y la lista de edición puede ir al final.
fn mp4_head(f: &mut std::fs::File) -> std::io::Result<Vec<u8>> {
    let size = f.metadata()?.len(); let (mut out, mut at) = (vec![], 0u64);
    while at + 8 <= size {
        f.seek(SeekFrom::Start(at))?; let mut h = [0u8; 16]; f.read_exact(&mut h[..8])?; let mut n = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
        if n == 1 { f.read_exact(&mut h[8..])?; n = u64::from_be_bytes(h[8..].try_into().unwrap()); } else if n == 0 { n = size - at; }
        if n < 8 || at.checked_add(n).is_none_or(|e| e > size) { break; }
        if at == 0 && &h[4..8] != b"ftyp" { break; }
        if [b"ftyp", b"moov"].iter().any(|k| &h[4..8] == *k) && n < 1 << 28 { f.seek(SeekFrom::Start(at))?; f.by_ref().take(n).read_to_end(&mut out)?; if &h[4..8] == b"moov" { break; } }
        at += n;
    }
    f.seek(SeekFrom::Start(0))?; Ok(out)
}
/// El trozo que hay que saltar al principio y el archivo listo para leerse.
pub fn source(p: &std::path::Path, ext: &str) -> Result<(Box<dyn MediaSource>, usize), String> {
    let e = |e: std::io::Error| e.to_string();
    if ["m4a", "mp4", "m4b", "m4v", "mov"].contains(&ext) { let mut f = std::fs::File::open(p).map_err(e)?; let k = edit_start(&mp4_head(&mut f).map_err(e)?); return Ok((Box::new(f), k)); }
    Ok((Box::new(std::fs::File::open(p).map_err(e)?), 0))
}
/// Sonido que llega por una tubería.
struct Piped<R>(R);
impl<R: Read> Read for Piped<R> { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { self.0.read(b) } }
impl<R> Seek for Piped<R> { fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> { Err(std::io::ErrorKind::Unsupported.into()) } }
impl<R: Read + Send + Sync> MediaSource for Piped<R> { fn is_seekable(&self) -> bool { false } fn byte_len(&self) -> Option<u64> { None } }
pub fn piped(r: impl Read + Send + Sync + 'static) -> Box<dyn MediaSource> { Box::new(Piped(r)) }
/// Un archivo que todavía se está escribiendo: al llegar al final espera a que haya más. `done` pasa a true cuando está completo.
pub struct Growing { file: std::fs::File, done: Arc<AtomicBool> }
pub fn growing(p: &std::path::Path, done: Arc<AtomicBool>) -> Result<(Box<dyn MediaSource>, usize), String> {
    let e = |e: std::io::Error| e.to_string(); let mut file = std::fs::File::open(p).map_err(e)?; let mut b = Vec::new(); Read::by_ref(&mut file).take(8192).read_to_end(&mut b).map_err(e)?;
    let (from, skip) = unfinished(&b); file.seek(SeekFrom::Start(from as u64)).map_err(e)?; Ok((Box::new(Growing { file, done }), skip))
}
/// Dónde empieza el sonido de un MP3 a medio escribir, y cuántas muestras sobran al principio.
/// ffmpeg deja a cero la ficha inicial hasta que acaba; leída así dice «cero de duración» y no se oiría nada hasta tener el archivo entero.
/// Las muestras son las que mete LAME delante: ya terminado se quitan solas, y así los cues caen en el mismo sitio.
fn unfinished(b: &[u8]) -> (usize, usize) {
    let id3 = if b.len() > 10 && &b[..3] == b"ID3" { 10 + b[6..10].iter().fold(0, |n, x| n << 7 | *x as usize & 127) } else { 0 }; let Some(f) = b.get(id3..).filter(|f| f.len() > 200 && f[0] == 255 && f[1] & 0xE0 == 0xE0) else { return (0, 0) };
    let Some(x) = f[..64].windows(4).position(|w| w == b"Xing" || w == b"Info") else { return (0, 0) }; if f[x + 8..x + 12] != [0; 4] { return (0, 0); }
    (x + 120..f.len() - 2).find(|i| f[*i] == 255 && f[i + 1] == f[1] && (f[i + 2] ^ f[2]) & 0x0C == 0).map_or((0, 0), |i| (id3 + i, 1105))
}
impl Read for Growing {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        // `done` se mira antes de leer: así no se pierde lo último que se escribió.
        loop { let end = self.done.load(Ordering::Acquire); let n = self.file.read(b)?; if n > 0 || end || b.is_empty() { return Ok(n); } thread::sleep(std::time::Duration::from_millis(40)); }
    }
}
impl Seek for Growing { fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> { Err(std::io::ErrorKind::Unsupported.into()) } }
impl MediaSource for Growing { fn is_seekable(&self) -> bool { false } fn byte_len(&self) -> Option<u64> { None } }

/// Decodifica y entrega cada trozo (frecuencia, izquierda, derecha). Devuelve la frecuencia del archivo.
fn parts(data: Vec<u8>, ext: &str, mut put: impl FnMut(u32, &[f32], &[f32])) -> Result<u32, String> {
    let skip = edit_start(&data);
    walk(Box::new(Cursor::new(data)), ext, skip, |_, _| {}, |_, sr, x, y, cut| { if cut < x.len() { put(sr, &x[cut..], &y[cut..]); } true })
}

pub const STOPPED: &str = "detenido";
/// Recorre el archivo paquete a paquete. `head` recibe el códec y las muestras que dice tener; `put`, cada paquete con su sonido y cuánto se le salta. Si `put` devuelve false, se detiene.
pub(crate) fn walk(src: Box<dyn MediaSource>, ext: &str, mut skip: usize, head: impl FnOnce(&AudioCodecParameters, Option<u64>), mut put: impl FnMut(Packet, u32, &[f32], &[f32], usize) -> bool) -> Result<u32, String> {
    let mut hint = Hint::new(); if !ext.is_empty() { hint.with_extension(ext); } let mut any = false;
    let mss = MediaSourceStream::new(src, Default::default());
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("sin pista de audio")?; let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("sin datos de audio")?; head(params, track.num_frames.filter(|n| *n > 0));
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| e.to_string())?;
    let (mut tmp, mut sr) = (Vec::<Vec<f32>>::new(), 0u32);
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, // archivo cortado: se usa lo que hay
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id != id { continue; }
        match decoder.decode(&packet) {
            Ok(b) => {
                let rate = b.spec().rate(); if sr == 0 { sr = rate; } else if sr != rate { return Err("la frecuencia cambia a mitad del archivo".into()); }
                b.copy_to_vecs_planar(&mut tmp);
            }
            Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => { if !put(packet, sr, &[], &[], 0) { return Err(STOPPED.into()); } continue; }
            Err(e) => return Err(e.to_string()),
        }
        let x: &[f32] = tmp.first().map_or(&[][..], |v| &v[..]); let y: &[f32] = tmp.get(1).map_or(x, |v| &v[..]);
        let cut = skip.min(x.len()); skip -= cut; any |= cut < x.len(); if !put(packet, sr, x, y, cut) { return Err(STOPPED.into()); }
    }
    if !any || sr == 0 { return Err("el archivo no contiene audio".into()); }
    Ok(sr)
}

fn gcd(a: usize, b: usize) -> usize { if b == 0 { a } else { gcd(b, a % b) } }

/// Remuestreo polifásico con sinc enventanada (Kaiser), repartido entre hilos.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to { return x.to_vec(); }
    let mut out = Vec::new(); let mut f = Flow::new(from, to); f.push(x, &mut out); f.finish(&mut out); out
}

/// Los filtros para pasar de una frecuencia a otra. Las posiciones de entrada llevan delante `half` muestras de silencio.
pub(crate) struct Bank { up: usize, down: usize, pub half: usize, taps: usize, bank: Vec<f32> }
impl Bank {
    pub fn new(from: u32, to: u32) -> Self {
    let g = gcd(from as usize, to as usize); let (up, down) = (to as usize / g, from as usize / g);
    let cut = (to as f64 / from as f64).min(1.0) * 0.96; let half = (32.0 / cut).ceil() as usize; let taps = 2 * half;
    let bessel = |x: f64| { let (mut s, mut t) = (1.0, 1.0); for k in 1..40 { t *= (x / 2.0 / k as f64).powi(2); s += t; } s };
    let beta = 9.0; let i0 = bessel(beta);
    let bank: Vec<f32> = (0..up).flat_map(|p| {
        let frac = p as f64 / up as f64;
        let row: Vec<f64> = (0..taps).map(|k| {
            let t = k as f64 - (half as f64 - 1.0) - frac; let u = t / half as f64;
            if u.abs() >= 1.0 { return 0.0; }
            let s = if t.abs() < 1e-9 { cut } else { (PI * t * cut).sin() / (PI * t) };
            s * bessel(beta * (1.0 - u * u).sqrt()) / i0
        }).collect();
        let sum: f64 = row.iter().sum(); row.into_iter().map(move |v| (v / sum) as f32)
    }).collect();
    Self { up, down, half, taps, bank }
    }
    /// Primera muestra de entrada, y cuántas, para calcular `n` de salida desde `at`.
    pub fn span(&self, at: usize, n: usize) -> (usize, usize) { let (a, z) = (at * self.down / self.up, (at + n - 1) * self.down / self.up); (a, z - a + 1 + self.taps) }
    /// Calcula la salida desde `at`; `buf` empieza en la posición `start` de la entrada.
    pub fn run(&self, buf: &[f32], start: usize, at: usize, out: &mut [f32], hands: usize) {
        let (up, down, taps, bank) = (self.up, self.down, self.taps, &self.bank[..]); let size = out.len().div_ceil(hands).max(1);
        let fill = move |from: usize, part: &mut [f32]| for (i, o) in part.iter_mut().enumerate() {
            let p = (from + i) * down; let (base, ph) = (p / up - start, p % up);
            let (src, k) = (&buf[base + 1..base + 1 + taps], &bank[ph * taps..(ph + 1) * taps]);
            let mut acc = [0f32; 16];
            for (a, b) in src.chunks_exact(16).zip(k.chunks_exact(16)) { for j in 0..16 { acc[j] += a[j] * b[j]; } }
            let rest = taps / 16 * 16; *o = acc.iter().sum::<f32>() + src[rest..].iter().zip(&k[rest..]).map(|(a, b)| a * b).sum::<f32>();
        };
        if hands <= 1 { fill(at, out); return; }
        thread::scope(|s| for (c, part) in out.chunks_mut(size).enumerate() { s.spawn(move || fill(at + c * size, part)); });
    }
}

/// Remuestreo por trozos: solo guarda la entrada que aún hace falta. Da lo mismo que hacerlo de una vez.
pub(crate) struct Flow { k: Bank, /// Entrada pendiente, y qué lugar ocupa su primera muestra.
    buf: Vec<f32>, start: usize, /// Muestras recibidas y entregadas.
    got: usize, done: usize }
impl Flow {
    pub fn new(from: u32, to: u32) -> Self { let k = Bank::new(from, to); Self { buf: vec![0f32; k.half], k, start: 0, got: 0, done: 0 } }
    pub fn push(&mut self, x: &[f32], out: &mut Vec<f32>) {
        self.buf.extend_from_slice(x); self.got += x.len();
        let ready = (self.start + self.buf.len()).saturating_sub(self.k.taps); self.run((ready * self.k.up).div_ceil(self.k.down), out);
    }
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        self.buf.resize(self.buf.len() + self.k.taps, 0.0); self.run((self.got * self.k.up).div_ceil(self.k.down), out);
    }
    /// Calcula las muestras de salida que faltan hasta `to`.
    fn run(&mut self, to: usize, out: &mut Vec<f32>) {
        let to = to.min((self.got * self.k.up).div_ceil(self.k.down)); if to <= self.done { return; }
        let old = out.len(); out.resize(old + to - self.done, 0.0); self.k.run(&self.buf, self.start, self.done, &mut out[old..], threads());
        self.done = to; let keep = (to * self.k.down / self.k.up).min(self.start + self.buf.len()); self.buf.drain(..keep - self.start); self.start = keep;
    }
}

/// Título, artista y duración en segundos, sin decodificar el archivo entero.
pub fn tags(path: &std::path::Path) -> (Option<String>, Option<String>) {
    use symphonia::core::meta::StandardTag;
    let Ok(f) = std::fs::File::open(path) else { return (None, None) }; let mut hint = Hint::new(); if let Some(e) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(e); }
    let Ok(mut format) = symphonia::default::get_probe().probe(&hint, MediaSourceStream::new(Box::new(f), Default::default()), FormatOptions::default(), MetadataOptions::default()) else { return (None, None) };
    let (mut title, mut artist) = (None, None); let mut meta = format.metadata();
    loop {
        if let Some(rev) = meta.current() { for t in &rev.media.tags { match &t.std { Some(StandardTag::TrackTitle(s)) => title = Some(s.trim().to_string()), Some(StandardTag::Artist(s)) => artist = Some(s.trim().to_string()), _ => {} } } }
        if meta.pop().is_none() { break; }
    }
    (title.filter(|s| !s.is_empty()), artist.filter(|s| !s.is_empty()))
}
