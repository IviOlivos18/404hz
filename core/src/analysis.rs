//! BPM, rejilla, tonalidad y onda.
use std::f64::consts::PI;
use std::thread;

pub const HOP: usize = 256;
const BINS: usize = 48;

/// Pico de cada banda por bloque y, en `body`, su fuerza media: juntas enseñan el golpe y lo que lo sostiene.
pub struct Wave { pub lo: Vec<u8>, pub mi: Vec<u8>, pub hi: Vec<u8>, pub body: [Vec<u8>; 3] }

pub fn threads() -> usize { thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8) }

/// Reparte `items` entre hilos y devuelve los resultados en orden.
fn spread<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let size = items.len().div_ceil(threads()).max(1);
    thread::scope(|s| {
        let jobs: Vec<_> = items.chunks(size).map(|c| { let f = &f; s.spawn(move || c.iter().map(f).collect::<Vec<R>>()) }).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    })
}

pub fn bands(l: &[f32], r: &[f32], sr: f64) -> (Wave, Vec<f32>) { let mut b = Bands::new(sr); b.push(l, r); (b.wave(0), b.env) }

/// La onda y los golpes, medidos según va llegando el audio.
pub struct Bands { a: f64, b: f64, z: [f64; 3], prev: [f64; 2], lo: Vec<f32>, mi: Vec<f32>, hi: Vec<f32>, pub env: Vec<f32>, body: [Vec<f32>; 3], rest: (Vec<f32>, Vec<f32>) }
impl Bands {
    pub fn new(sr: f64) -> Self { Self { a: 1.0 - (-2.0 * PI * 180.0 / sr).exp(), b: 1.0 - (-2.0 * PI * 2500.0 / sr).exp(), z: [0.0; 3], prev: [0.0; 2], lo: vec![], mi: vec![], hi: vec![], env: vec![], body: Default::default(), rest: (vec![], vec![]) } }
    pub fn push(&mut self, l: &[f32], r: &[f32]) {
        let k = if self.rest.0.is_empty() { 0 } else { (HOP - self.rest.0.len()).min(l.len()) };
        if k > 0 { self.rest.0.extend_from_slice(&l[..k]); self.rest.1.extend_from_slice(&r[..k]); if self.rest.0.len() < HOP { return; } let (a, b) = std::mem::take(&mut self.rest); self.hop(&a, &b); }
        let (l, r) = (&l[k..], &r[k..]); let (a, b) = (l.chunks_exact(HOP), r.chunks_exact(HOP)); let (x, y) = (a.remainder(), b.remainder());
        for (l, r) in a.zip(b) { self.hop(l, r); } self.rest.0.extend_from_slice(x); self.rest.1.extend_from_slice(y);
    }
    fn hop(&mut self, l: &[f32], r: &[f32]) {
        let (a, b) = (self.a, self.b); let [mut l1, mut l2, mut m1] = self.z; let (mut pl, mut pm, mut ph, mut el, mut em, mut eh) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
        for (x, y) in l.iter().zip(r) {
            let x = (*x as f64 + *y as f64) / 2.0;
            l1 += a * (x - l1); l2 += a * (l1 - l2); m1 += b * (x - m1);
            let (h, m) = (x - m1, m1 - l2);
            pl = pl.max(l2.abs()); pm = pm.max(m.abs()); ph = ph.max(h.abs());
            el += l2 * l2; em += m * m; eh += h * h;
        }
        self.z = [l1, l2, m1]; self.lo.push(pl as f32); self.mi.push(pm as f32); self.hi.push(ph as f32); for (b, e) in self.body.iter_mut().zip([el, em, eh]) { b.push((e / HOP as f64).sqrt() as f32); }
        let gl = (300.0 * (el / HOP as f64).sqrt()).ln_1p();
        let gh = (300.0 * (eh / HOP as f64).sqrt()).ln_1p();
        self.env.push(((gl - self.prev[0]).max(0.0) + 0.35 * (gh - self.prev[1]).max(0.0)) as f32); self.prev = [gl, gh];
    }
    /// La onda de lo que ha llegado; si la canción mide `len` muestras, lo que falta sale vacío.
    pub fn wave(&self, len: usize) -> Wave {
        let top = self.lo.iter().chain(&self.mi).chain(&self.hi).fold(1e-6f64, |t, x| t.max(*x as f64)); let n = (len / HOP).max(self.lo.len());
        let q = |f: &[f32]| { let mut v: Vec<u8> = f.iter().map(|x| ((*x as f64 / top).sqrt() * 255.0).min(255.0) as u8).collect(); v.resize(n, 0); v };
        Wave { lo: q(&self.lo), mi: q(&self.mi), hi: q(&self.hi), body: [q(&self.body[0]), q(&self.body[1]), q(&self.body[2])] }
    }
}

struct Fold { s: f64, bi: usize, h: [f32; BINS] }
fn fold(env: &[f32], from: usize, to: usize, period: f64) -> Fold {
    let mut h = [0f32; BINS];
    for (c, e) in env[from..to].iter().enumerate() {
        if *e > 0.0 {
            let x = ((c + from) as f64 / period).fract() * BINS as f64;
            let i = x as usize; let f = x - i as f64; let e = *e as f64;
            h[i % BINS] = (h[i % BINS] as f64 + e * (1.0 - f)) as f32;
            h[(i + 1) % BINS] = (h[(i + 1) % BINS] as f64 + e * f) as f32;
        }
    }
    let (mut s, mut sum, mut best, mut bi) = (0f64, 0f64, 0f64, 0);
    for i in 0..BINS {
        let x = h[(i + BINS - 1) % BINS] as f64 * 0.5 + h[i] as f64 + h[(i + 1) % BINS] as f64 * 0.5;
        s += x * x; sum += x;
        if x > best { best = x; bi = i; }
    }
    Fold { s: s - sum * sum / BINS as f64, bi, h }
}

/// Tempo y primer golpe.
pub fn tempo(env: &[f32], sr: f64) -> (f64, f64) { beat_of(env, sr, true) }
/// Como medían las versiones hasta la 1.1.0: a veces se quedaba en 4/5 o 4/3 del tempo real. Solo sirve para reconocer esas medidas y rehacerlas.
pub fn tempo_old(env: &[f32], sr: f64) -> (f64, f64) { beat_of(env, sr, false) }
fn beat_of(env: &[f32], sr: f64, both: bool) -> (f64, f64) {
    let (fps, n) = (sr / HOP as f64, env.len());
    if (n as f64) < fps * 4.0 { return (120.0, 0.0); }
    let span = n.min((fps * 60.0) as usize); let from = (n - span) / 2;
    let steps = |mut b: f64, end: f64, step: f64, last: bool| { let mut v = vec![]; while b < end || (last && b <= end) { v.push(b); b += step; } v };
    let pick = |list: &[f64], score: &(dyn Fn(f64) -> f64 + Sync)| {
        let s = spread(list, |b| score(*b)); let (mut bpm, mut best) = (120.0, -1.0);
        for (b, s) in list.iter().zip(s) { if s > best { best = s; bpm = *b; } }
        (bpm, best)
    };
    // En el tempo de verdad también encajan las corcheas: por eso puntúa junto con su doble.
    let score = |a: usize, z: usize, b: f64| fold(env, a, z, fps * 60.0 / b).s + if both { fold(env, a, z, fps * 30.0 / b).s } else { 0.0 };
    let (c0, _) = pick(&steps(70.0, 180.0, 0.1, false), &|b| score(from, from + span, b) * (-0.5 * ((b / 122.0).log2() / 0.7).powi(2)).exp());
    let (mut bpm, bs) = pick(&steps(c0 - 0.4, c0 + 0.4, 0.01, true), &|b| score(0, n, b));
    let r = (bpm + 0.5).floor();
    if (r - bpm).abs() < 0.12 && score(0, n, r) > bs * 0.9 { bpm = r; }
    bpm = (bpm * 100.0 + 0.5).floor() / 100.0;
    let period = fps * 60.0 / bpm; let f = fold(env, 0, n, period);
    let (mut num, mut den) = (0f64, 1e-9f64);
    for d in 0..3usize { let w = f.h[(f.bi + d + BINS - 1) % BINS] as f64; num += w * (d as f64 - 1.0); den += w; }
    let beat = 60.0 / bpm * sr;
    let mut phase = (((f.bi as f64 + num / den) / BINS as f64 * period + 0.5) * HOP as f64).rem_euclid(beat);
    if beat - phase < 0.012 * sr { phase = 0.0; }
    (bpm, phase)
}

/// Afina la rejilla con el ataque real de cada golpe: `tempo` acierta a unos milisegundos, esto a menos de uno, y sin irse al final de la canción.
pub fn refine(l: &[f32], r: &[f32], sr: f64, bpm: f64, first: f64) -> (f64, f64) {
    let n = l.len().min(r.len()); let mut v = Rise::default(); v.push(&l[..n], &r[..n]); refine_rise(&v.v, n, sr, bpm, first)
}
const STEP: usize = 32;
/// Subida de energía cada 32 muestras, medida según llega el audio.
#[derive(Default)]
pub struct Rise { pub v: Vec<f32>, sum: f64, n: usize, old: f64, was: f64 }
impl Rise {
    /// Muestras recibidas.
    pub fn len(&self) -> usize { self.n }
    pub fn is_empty(&self) -> bool { self.n == 0 }
    pub fn push(&mut self, l: &[f32], r: &[f32]) {
        for (x, y) in l.iter().zip(r) {
            self.sum += ((*x + *y) as f64 * 0.5).powi(2); self.n += 1;
            if self.n % STEP == 0 { let v = (300.0 * (self.sum / STEP as f64).sqrt()).ln_1p(); let low = self.old.max(self.was); self.v.push((v - low).max(0.0) as f32); self.old = self.was; self.was = v; self.sum = 0.0; }
        }
    }
}
/// Lo mismo que `refine`, con las subidas ya medidas de una canción de `n` muestras.
pub fn refine_rise(rise: &[f32], n: usize, sr: f64, bpm: f64, first: f64) -> (f64, f64) {
    let beat = 60.0 / bpm * sr; let total = ((n as f64 - first) / beat) as usize; if total < 16 { return (bpm, first); }
    let reach = (0.035 * sr / STEP as f64) as i64;
    // Desfase del ataque en un tramo de golpes, y lo claro que se oye.
    let look = |from: usize, to: usize| -> Option<(f64, f64)> {
        let mut h = vec![0f64; (2 * reach + 1) as usize]; for i in from..to { let c = ((first + i as f64 * beat) / STEP as f64).round() as i64; for (k, h) in h.iter_mut().enumerate() { let j = c + k as i64 - reach; if j >= 0 && (j as usize) < rise.len() { *h += rise[j as usize] as f64; } } }
        let sum: f64 = h.iter().sum(); if sum <= 0.0 { return None; } let k = (0..h.len()).max_by(|a, b| h[*a].total_cmp(&h[*b])).unwrap(); let (a, b) = (k.saturating_sub(1), (k + 1).min(h.len() - 1)); let w: f64 = (a..=b).map(|i| h[i]).sum(); let at = (a..=b).map(|i| i as f64 * h[i]).sum::<f64>() / w; Some(((at - reach as f64) * STEP as f64, w / sum))
    };
    let mut p: Vec<(f64, f64, f64)> = (0..total / 16).filter_map(|s| look(s * 16, s * 16 + 16).map(|(o, w)| (s as f64 * 16.0 + 7.5, o, w))).filter(|x| x.2 > 0.12).collect(); if p.len() < 2 { return (bpm, first); }
    let line = |p: &[(f64, f64, f64)]| { let w: f64 = p.iter().map(|x| x.2).sum(); let (mx, my) = (p.iter().map(|x| x.0 * x.2).sum::<f64>() / w, p.iter().map(|x| x.1 * x.2).sum::<f64>() / w); let (a, b) = p.iter().fold((0.0, 1e-9), |s, x| (s.0 + x.2 * (x.0 - mx) * (x.1 - my), s.1 + x.2 * (x.0 - mx).powi(2))); let k = if p.len() < 4 { 0.0 } else { a / b }; (my - k * mx, k) };
    let mut fit = line(&p); for _ in 0..3 { let mut e: Vec<f64> = p.iter().map(|x| (x.1 - fit.0 - fit.1 * x.0).abs()).collect(); e.sort_by(f64::total_cmp); let far = (e[e.len() / 2] * 3.0).max(0.001 * sr); let keep: Vec<_> = p.iter().copied().filter(|x| (x.1 - fit.0 - fit.1 * x.0).abs() <= far).collect(); if keep.len() < 2 || keep.len() == p.len() { break; } p = keep; fit = line(&p); }
    // Golpes que no se ponen de acuerdo: es una canción tocada a mano y se deja como estaba.
    let miss = p.iter().map(|x| (x.1 - fit.0 - fit.1 * x.0).abs()).sum::<f64>() / p.len() as f64; if miss > 0.006 * sr { return (bpm, first); }
    let round = (bpm - bpm.round()).abs() < 1e-9 && (fit.1 * total as f64).abs() < 0.003 * sr; let k = if round { 0.0 } else { fit.1 }; let start = if round { p.iter().map(|x| x.1 * x.2).sum::<f64>() / p.iter().map(|x| x.2).sum::<f64>() } else { fit.0 };
    let beat = beat + k; let mut at = first + start; while at < -0.0005 * sr { at += beat; } (60.0 * sr / beat, at.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Peor error de la rejilla, en ms, en toda la canción.
    fn off(start: f64, real: f64) -> (f64, f64) {
        let sr = 48000.0; let n = (sr * 200.0) as usize; let beat = 60.0 / real * sr; let mut l = vec![0f32; n]; let mut seed = 7u32; let mut noise = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); seed as f32 / u32::MAX as f32 - 0.5 };
        for (i, x) in l.iter_mut().enumerate() { let t = i as f64 - start; if t < 0.0 { continue; } let q = (t % beat) / sr; *x += ((2.0 * PI * (50.0 * q + 6.0 * (1.0 - (-q * 30.0).exp()))).sin() * (-q * 9.0).exp() * 0.6) as f32; let h = ((t + beat / 2.0) % beat) / sr; *x += noise() * (-h * 45.0).exp() as f32 * 0.3; *x += noise() * 0.01 + (2.0 * PI * 330.0 * i as f64 / sr).sin() as f32 * 0.05; }
        let (_, env) = bands(&l, &l, sr); let (b, f) = tempo(&env, sr); let near = |x: f64, from: f64, w: f64| (x - (from + ((x - from) / w).round() * w)).abs() / sr * 1000.0;
        // El doble o la mitad del tempo también valen, mientras cada marca caiga en un golpe.
        let worst = |b: f64, f: f64| { let w = 60.0 / b * sr; let (from, a, to, c) = if b < real * 0.75 { (f, w, start, beat) } else { (start, beat, f, w) }; (0..(190.0 * sr / a) as usize).map(|i| near(from + i as f64 * a, to, c)).fold(0f64, f64::max) }; let (b2, f2) = refine(&l, &l, sr, b, f); (worst(b, f), worst(b2, f2))
    }
    /// Con HZ404_SONGS=lista.txt enseña cómo puntúa cada tempo posible.
    #[test] fn mira_canciones() {
        let Some(l) = std::env::var_os("HZ404_SONGS") else { return }; for p in std::fs::read_to_string(l).unwrap().lines() {
            let ext = p.rsplit('.').next().unwrap().to_lowercase(); let Ok((l, r, sr)) = crate::audio::decode(std::fs::read(p).unwrap(), &ext) else { println!("no abre {p}"); continue }; let sr = sr as f64; let (_, env) = bands(&l, &r, sr); let (b, _) = tempo(&env, sr); let fps = sr / HOP as f64;
            let n = env.len(); let span = n.min((fps * 60.0) as usize); let from = (n - span) / 2; let list: Vec<f64> = (0..3700).map(|i| 33.0 + i as f64 * 0.1).collect(); let s = spread(&list, |b| fold(&env, from, from + span, fps * 60.0 / *b).s); let e: f64 = env[from..from + span].iter().map(|x| *x as f64).sum::<f64>().powi(2); let at = |b: f64| { let i = ((b - 33.0) * 10.0).round() as i64; (i - 1..=i + 1).filter_map(|i| s.get(i.max(0) as usize)).fold(0f64, |a, b| a.max(*b)) / e * 48.0 };
            let prior = |b: f64, w: f64| (-0.5 * ((b / 122.0).log2() / w).powi(2)).exp(); let best = |f: &dyn Fn(f64) -> f64| (700..1900).map(|i| i as f64 / 10.0).max_by(|a, b| f(*a).total_cmp(&f(*b))).unwrap();
            let r = [best(&|b| at(b) * prior(b, 0.7)), best(&|b| (at(b) + at(2.0 * b)) * prior(b, 0.7)), best(&|b| (at(b) + at(2.0 * b)) * prior(b, 1.0)), best(&|b| (at(b) + at(2.0 * b) + 0.5 * at(b / 2.0)) * prior(b, 0.7)), best(&|b| at(b).max(at(2.0 * b)) * prior(b, 0.9)), best(&|b| (at(b) * at(2.0 * b)).sqrt() * prior(b, 0.7))];
            println!("{:<34.34} {b:7.2} | {}  | {}", p.rsplit('/').next().unwrap(), r.map(|x| format!("{x:6.1}")).join(" "), [b, b * 1.25, b * 0.625, b * 2.0 / 3.0, b * 0.75, b / 2.0, b * 2.0].map(|x| format!("{x:.0}:{:.2}", at(x))).join(" "));
        }
    }
    #[test] fn las_marcas_caen_en_el_golpe() { for (start, real) in [(0.0, 124.0), (7000.0, 128.0), (20011.0, 99.373), (3333.0, 140.0), (15000.0, 87.216), (9999.0, 174.5)] { let (a, b) = off(start, real); println!("{real}: antes {a:.2} ms, ahora {b:.2} ms"); assert!(b < 1.5, "{real}: {b}"); } }
}

fn fft(re: &mut [f64], im: &mut [f64], tw: &[(f64, f64)]) {
    let n = re.len(); let mut j = 0;
    for i in 1..n {
        let mut b = n >> 1; while j & b != 0 { j ^= b; b >>= 1; } j ^= b;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let (half, stride) = (len / 2, n / len);
        for i in (0..n).step_by(len) {
            for k in 0..half {
                let (c, s) = tw[k * stride]; let (p, o) = (i + k, i + k + half);
                let (xr, xi) = (re[o] * c - im[o] * s, re[o] * s + im[o] * c);
                re[o] = re[p] - xr; im[o] = im[p] - xi; re[p] += xr; im[p] += xi;
            }
        }
        len <<= 1;
    }
}

pub fn key(l: &[f32], r: &[f32], sr: f64) -> String { key_of(l.len(), sr, |o, n| (l[o..o + n].to_vec(), r[o..o + n].to_vec())) }
/// Escucha hasta 80 trozos repartidos por la canción; `get` da `n` muestras desde un punto.
pub fn key_of(len: usize, sr: f64, mut get: impl FnMut(usize, usize) -> (Vec<f32>, Vec<f32>)) -> String {
    const D: usize = 8; const N: usize = 4096; const NEED: usize = N * D;
    if len < NEED { return String::new(); }
    let sr2 = sr / D as f64; let frames = 80.min(len / NEED);
    let tw: Vec<(f64, f64)> = (0..N / 2).map(|k| { let w = -2.0 * PI * k as f64 / N as f64; (w.cos(), w.sin()) }).collect();
    let heard: Vec<Vec<f64>> = (0..frames).map(|f| { let o = (f as f64 * (len - NEED) as f64 / (frames - 1).max(1) as f64) as usize; let (l, r) = get(o, NEED); l.chunks(D).zip(r.chunks(D)).map(|(a, b)| a.iter().zip(b).map(|(x, y)| *x as f64 + *y as f64).sum()).collect() }).collect();
    let parts = spread(&heard, |v| {
        let (mut re, mut im) = (vec![0f64; N], vec![0f64; N]);
        for (i, s) in v.iter().enumerate().take(N) { re[i] = s * (0.5 - 0.5 * (2.0 * PI * i as f64 / N as f64).cos()); }
        fft(&mut re, &mut im, &tw);
        let (mut fr, mut sum) = ([0f64; 12], 1e-9f64);
        let mag = |k: usize| re[k].hypot(im[k]);
        let mut k = (130.0 * N as f64 / sr2).ceil() as usize;
        while (k as f64) < 1400.0 * N as f64 / sr2 {
            let (m, a, b) = (mag(k), mag(k - 1), mag(k + 1));
            if m >= a && m >= b {
                let f = (k as f64 + 0.5 * (b - a) / (2.0 * m - a - b + 1e-12)) * sr2 / N as f64;
                let note = 69.0 + 12.0 * (f / 440.0).log2(); let near = (note + 0.5).floor();
                if (note - near).abs() <= 0.3 { let w = m.sqrt(); fr[(near as i64).rem_euclid(12) as usize] += w; sum += w; }
            }
            k += 1;
        }
        fr.map(|x| x / sum)
    });
    let mut chroma = [0f64; 12];
    for p in parts { for i in 0..12 { chroma[i] += p[i]; } }
    const MAJ: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.6, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    const NAMES: [&str; 12] = ["Do", "Do♯", "Re", "Mi♭", "Mi", "Fa", "Fa♯", "Sol", "La♭", "La", "Si♭", "Si"];
    let corr = |p: &[f64; 12], r: usize| {
        let (ma, mb) = (chroma.iter().sum::<f64>() / 12.0, p.iter().sum::<f64>() / 12.0);
        let (mut xy, mut xx, mut yy) = (0f64, 0f64, 0f64);
        for i in 0..12 { let (x, y) = (chroma[(i + r) % 12] - ma, p[i] - mb); xy += x * y; xx += x * x; yy += y * y; }
        let d = xx * yy; xy / (if d == 0.0 { 1.0 } else { d }).sqrt()
    };
    let (mut best, mut out) = (-2f64, String::new());
    for (r, name) in NAMES.iter().enumerate() {
        let (a, b) = (corr(&MAJ, r), corr(&MIN, r));
        if a > best { best = a; out = name.to_string(); }
        if b > best { best = b; out = format!("{name}m"); }
    }
    out
}
