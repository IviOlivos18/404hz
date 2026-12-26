//! Abre un archivo de audio en memoria y lo lleva a la frecuencia de la tarjeta.
//! Sin AAC/MP4 a propósito: Symphonia no recorta el arranque del códec y movería 23 ms los cues ya guardados. Esos los abre Chromium.
use crate::analysis::threads;
use std::{f64::consts::PI, io::Cursor, thread};
use symphonia::core::{codecs::audio::AudioDecoderOptions, errors::Error, formats::{probe::Hint, FormatOptions, TrackType}, io::MediaSourceStream, meta::MetadataOptions};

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
    let mut hint = Hint::new(); if !ext.is_empty() { hint.with_extension(ext); }
    let skip = edit_start(&data);
    let mss = MediaSourceStream::new(Box::new(Cursor::new(data)), Default::default());
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("sin pista de audio")?; let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("sin datos de audio")?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| e.to_string())?;
    let (mut l, mut r, mut tmp, mut sr) = (Vec::new(), Vec::new(), Vec::<Vec<f32>>::new(), 0u32);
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
                match tmp.len() { 0 => {} 1 => { l.extend_from_slice(&tmp[0]); r.extend_from_slice(&tmp[0]); } _ => { l.extend_from_slice(&tmp[0]); r.extend_from_slice(&tmp[1]); } }
            }
            Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    if skip > 0 && skip < l.len() { l.drain(..skip); r.drain(..skip); }
    if l.is_empty() || sr == 0 { return Err("el archivo no contiene audio".into()); }
    Ok((l, r, sr))
}

fn gcd(a: usize, b: usize) -> usize { if b == 0 { a } else { gcd(b, a % b) } }

/// Remuestreo polifásico con sinc enventanada (Kaiser), repartido entre hilos.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to { return x.to_vec(); }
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
    let n = (x.len() * up).div_ceil(down); let mut out = vec![0f32; n]; let size = n.div_ceil(threads()).max(1);
    let mut pad = vec![0f32; half]; pad.extend_from_slice(x); pad.resize(pad.len() + taps, 0.0); let (pad, bank) = (&pad, &bank);
    thread::scope(|s| for (c, part) in out.chunks_mut(size).enumerate() {
        s.spawn(move || for (i, o) in part.iter_mut().enumerate() {
            let at = (c * size + i) * down; let (base, ph) = (at / up, at % up);
            let (src, k) = (&pad[base + 1..base + 1 + taps], &bank[ph * taps..(ph + 1) * taps]);
            let mut acc = [0f32; 16];
            for (a, b) in src.chunks_exact(16).zip(k.chunks_exact(16)) { for j in 0..16 { acc[j] += a[j] * b[j]; } }
            let rest = taps / 16 * 16; *o = acc.iter().sum::<f32>() + src[rest..].iter().zip(&k[rest..]).map(|(a, b)| a * b).sum::<f32>();
        });
    });
    out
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
