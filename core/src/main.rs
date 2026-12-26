//! hz404-core <frecuencia> <extensión> <pcm|scan|both>: lee un archivo de audio por la entrada y escribe el resultado.
//! Salida: "HZ4\0", u32 muestras (0 si no se pidió el audio), u32 pasos de onda, u32 reservado, y luego L y R en f32, lo, mi, hi y un JSON hasta el final.
use hz404_core::{analysis, audio};
use std::io::{self, Read, Write};
use std::thread;

fn bytes(v: &[f32]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) } }

fn run() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let [to, ext, mode] = a.as_slice() else { return Err("faltan argumentos".into()) };
    let to: u32 = to.parse().ok().filter(|r| (8000..=384000).contains(r)).ok_or("frecuencia no válida")?;
    let mut data = Vec::new(); io::stdin().read_to_end(&mut data).map_err(|e| e.to_string())?;
    let t = std::time::Instant::now(); let (l, r, from) = audio::decode(data, ext)?; let t1 = t.elapsed();
    let (l, r) = if from == to { (l, r) } else { (audio::resample(&l, from, to), audio::resample(&r, from, to)) }; let t2 = t.elapsed();
    let sr = to as f64; let dur = l.len() as f64 / sr;
    if std::env::var_os("HZ404_TIMES").is_some() { eprintln!("abrir {t1:?}, remuestrear {:?}", t2 - t1); }
    let look = mode != "pcm"; let steps = if look { l.len() / analysis::HOP } else { 0 }; let frames = if mode == "scan" { 0 } else { l.len() };
    let mut head = b"HZ4\0".to_vec(); for x in [frames, steps, 0] { head.extend((x as u32).to_le_bytes()); }
    // El audio sale mientras se analiza: así no se suman los dos tiempos.
    thread::scope(|s| {
        let key = s.spawn(|| if look { analysis::key(&l, &r, sr) } else { String::new() });
        let rest = s.spawn(|| look.then(|| { let (w, env) = analysis::bands(&l, &r, sr); (w, analysis::tempo(&env, sr)) }));
        let mut out = io::stdout().lock(); let mut put = |b: &[u8]| out.write_all(b).map_err(|e| e.to_string());
        put(&head)?; if frames > 0 { put(bytes(&l))?; put(bytes(&r))?; }
        let key = key.join().unwrap();
        let json = if let Some((w, (bpm, first))) = rest.join().unwrap() { put(&w.lo)?; put(&w.mi)?; put(&w.hi)?; format!("{{\"dur\":{dur},\"bpm\":{bpm},\"first\":{first},\"key\":\"{key}\"}}") } else { format!("{{\"dur\":{dur}}}") };
        put(json.as_bytes())?; out.flush().map_err(|e| e.to_string())
    })
}

fn main() { if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); } }
