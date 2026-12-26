//! Tarjeta de sonido: elige aparato, reparte master y cascos por los canales y graba a WAV.
use crate::{dsp::S, mixer::{Mixer, Shared}};
use cpal::{FromSample, SizedSample, traits::{DeviceTrait, HostTrait, StreamTrait}};
use std::{io::{Seek, SeekFrom, Write}, path::PathBuf, sync::{Arc, atomic::{AtomicU8, Ordering::Relaxed}}, time::Duration};

pub struct Output { _stream: cpal::Stream, pub sr: f64, pub channels: u16, pub name: String, pub latency_ms: f64 }
/// 0 = solo master, 1 = cascos en los canales 3-4, 2 = master a la izquierda y cascos a la derecha.
pub type Mode = Arc<AtomicU8>;

pub fn devices() -> Vec<String> {
    let mut v: Vec<String> = cpal::default_host().output_devices().map(|d| d.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect()).unwrap_or_default(); let mut seen = std::collections::HashSet::new(); v.retain(|x| seen.insert(x.clone())); v
}
fn build<T: SizedSample + FromSample<f32>>(dev: &cpal::Device, cfg: cpal::StreamConfig, sh: Arc<Shared>, mode: Mode) -> Result<cpal::Stream, String> {
    let ch = cfg.channels as usize; let mut mixer = Mixer::new(cfg.sample_rate as f64, sh); let (mut a, mut b) = (vec![[0f32; 2]; 1024], vec![[0f32; 2]; 1024]);
    dev.build_output_stream(cfg, move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let m = mode.load(Relaxed);
        for part in data.chunks_mut(1024 * ch) {
            let n = part.len() / ch; mixer.process(&mut a[..n], &mut b[..n]);
            for (i, f) in part.chunks_mut(ch).enumerate() {
                let (x, q): (S, S) = (a[i], b[i]); let mono = |v: S| (v[0] + v[1]) * 0.5;
                for (c, o) in f.iter_mut().enumerate() { *o = T::from_sample(match (m, c) { (2, 0) => mono(x), (2, 1) => mono(q), (_, 0) if ch == 1 => mono(x), (_, 0 | 1) => x[c], (1, 2 | 3) => q[c - 2], _ => 0.0 }); }
            }
        }
    }, |e| eprintln!("sonido: {e}"), None).map_err(|e| e.to_string())
}
pub fn open(name: Option<&str>, mode: Mode, sh: Arc<Shared>) -> Result<Output, String> {
    let host = cpal::default_host(); let dev = match name { Some(n) => host.output_devices().map_err(|e| e.to_string())?.find(|d| d.description().is_ok_and(|x| x.name() == n)).ok_or(format!("no encuentro la salida {n}"))?, None => host.default_output_device().ok_or("no hay ninguna salida de sonido")? };
    let def = dev.default_output_config().map_err(|e| e.to_string())?; let sr = def.sample_rate(); let want = if mode.load(Relaxed) == 1 { 4 } else { def.channels().clamp(1, 2) };
    let list: Vec<_> = dev.supported_output_configs().map_err(|e| e.to_string())?.filter(|c| c.min_sample_rate() <= sr && c.max_sample_rate() >= sr).collect();
    let rank = |f: cpal::SampleFormat| match f { cpal::SampleFormat::F32 => 0, cpal::SampleFormat::I32 => 1, cpal::SampleFormat::I16 => 2, _ => 9 };
    let pick = list.iter().filter(|c| c.channels() >= want && rank(c.sample_format()) < 9).min_by_key(|c| (c.channels(), rank(c.sample_format())));
    let Some(pick) = pick else { return Err(if want == 4 { "esta salida no tiene los canales 3 y 4".into() } else { "esta salida no ofrece un formato conocido".into() }) };
    let name = dev.description().map(|d| d.name().to_string()).unwrap_or_default(); let mut last = String::new();
    // Bloques cortos para que responda al tacto; si la tarjeta no los admite, los que ella prefiera.
    for size in [cpal::BufferSize::Fixed(256), cpal::BufferSize::Fixed(512), cpal::BufferSize::Default] {
        let cfg = cpal::StreamConfig { channels: pick.channels(), sample_rate: sr, buffer_size: size };
        let r = match pick.sample_format() { cpal::SampleFormat::F32 => build::<f32>(&dev, cfg, sh.clone(), mode.clone()), cpal::SampleFormat::I32 => build::<i32>(&dev, cfg, sh.clone(), mode.clone()), _ => build::<i16>(&dev, cfg, sh.clone(), mode.clone()) };
        match r.and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) {
            Ok(s) => return Ok(Output { _stream: s, sr: sr as f64, channels: pick.channels(), name, latency_ms: if let cpal::BufferSize::Fixed(n) = size { n as f64 / sr as f64 * 1000.0 } else { 0.0 } }), Err(e) => last = e,
        }
    }
    Err(last)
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
