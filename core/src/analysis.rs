//! BPM, rejilla, tonalidad y onda. Mismo algoritmo que worker.js: si cambias uno, cambia el otro.
use std::f64::consts::PI;
use std::thread;

pub const HOP: usize = 256;
const BINS: usize = 48;

pub struct Wave { pub lo: Vec<u8>, pub mi: Vec<u8>, pub hi: Vec<u8> }

pub fn threads() -> usize { thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8) }

/// Reparte `items` entre hilos y devuelve los resultados en orden.
fn spread<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let size = items.len().div_ceil(threads()).max(1);
    thread::scope(|s| {
        let jobs: Vec<_> = items.chunks(size).map(|c| { let f = &f; s.spawn(move || c.iter().map(f).collect::<Vec<R>>()) }).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    })
}

pub fn bands(l: &[f32], r: &[f32], sr: f64) -> (Wave, Vec<f32>) {
    let n = l.len() / HOP;
    let (mut lo, mut mi, mut hi, mut env) = (vec![0f32; n], vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    let (a, b) = (1.0 - (-2.0 * PI * 180.0 / sr).exp(), 1.0 - (-2.0 * PI * 2500.0 / sr).exp());
    let (mut l1, mut l2, mut m1, mut prev_low, mut prev_hi) = (0f64, 0f64, 0f64, 0f64, 0f64);
    for c in 0..n {
        let (mut pl, mut pm, mut ph, mut el, mut eh) = (0f64, 0f64, 0f64, 0f64, 0f64);
        for (x, y) in l[c * HOP..(c + 1) * HOP].iter().zip(&r[c * HOP..(c + 1) * HOP]) {
            let x = (*x as f64 + *y as f64) / 2.0;
            l1 += a * (x - l1); l2 += a * (l1 - l2); m1 += b * (x - m1);
            let (h, m) = (x - m1, m1 - l2);
            pl = pl.max(l2.abs()); pm = pm.max(m.abs()); ph = ph.max(h.abs());
            el += l2 * l2; eh += h * h;
        }
        lo[c] = pl as f32; mi[c] = pm as f32; hi[c] = ph as f32;
        let gl = (300.0 * (el / HOP as f64).sqrt()).ln_1p();
        let gh = (300.0 * (eh / HOP as f64).sqrt()).ln_1p();
        env[c] = ((gl - prev_low).max(0.0) + 0.35 * (gh - prev_hi).max(0.0)) as f32;
        prev_low = gl; prev_hi = gh;
    }
    let top = lo.iter().chain(&mi).chain(&hi).fold(1e-6f64, |t, x| t.max(*x as f64));
    let q = |f: Vec<f32>| f.into_iter().map(|x| ((x as f64 / top).sqrt() * 255.0).min(255.0) as u8).collect();
    (Wave { lo: q(lo), mi: q(mi), hi: q(hi) }, env)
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

pub fn tempo(env: &[f32], sr: f64) -> (f64, f64) {
    let (fps, n) = (sr / HOP as f64, env.len());
    if (n as f64) < fps * 4.0 { return (120.0, 0.0); }
    let span = n.min((fps * 60.0) as usize); let from = (n - span) / 2;
    let steps = |mut b: f64, end: f64, step: f64, last: bool| { let mut v = vec![]; while b < end || (last && b <= end) { v.push(b); b += step; } v };
    let pick = |list: &[f64], score: &(dyn Fn(f64) -> f64 + Sync)| {
        let s = spread(list, |b| score(*b)); let (mut bpm, mut best) = (120.0, -1.0);
        for (b, s) in list.iter().zip(s) { if s > best { best = s; bpm = *b; } }
        (bpm, best)
    };
    let (c0, _) = pick(&steps(70.0, 180.0, 0.1, false), &|b| fold(env, from, from + span, fps * 60.0 / b).s * (-0.5 * ((b / 122.0).log2() / 0.7).powi(2)).exp());
    let (mut bpm, bs) = pick(&steps(c0 - 0.4, c0 + 0.4, 0.01, true), &|b| fold(env, 0, n, fps * 60.0 / b).s);
    let r = (bpm + 0.5).floor();
    if (r - bpm).abs() < 0.12 && fold(env, 0, n, fps * 60.0 / r).s > bs * 0.9 { bpm = r; }
    bpm = (bpm * 100.0 + 0.5).floor() / 100.0;
    let period = fps * 60.0 / bpm; let f = fold(env, 0, n, period);
    let (mut num, mut den) = (0f64, 1e-9f64);
    for d in 0..3usize { let w = f.h[(f.bi + d + BINS - 1) % BINS] as f64; num += w * (d as f64 - 1.0); den += w; }
    let beat = 60.0 / bpm * sr;
    let mut phase = (((f.bi as f64 + num / den) / BINS as f64 * period + 0.5) * HOP as f64).rem_euclid(beat);
    if beat - phase < 0.012 * sr { phase = 0.0; }
    (bpm, phase)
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

pub fn key(l: &[f32], r: &[f32], sr: f64) -> String {
    const D: usize = 8; const N: usize = 4096; const NEED: usize = N * D;
    if l.len() < NEED { return String::new(); }
    let sr2 = sr / D as f64; let frames = 80.min(l.len() / NEED);
    let tw: Vec<(f64, f64)> = (0..N / 2).map(|k| { let w = -2.0 * PI * k as f64 / N as f64; (w.cos(), w.sin()) }).collect();
    let parts = spread(&(0..frames).collect::<Vec<_>>(), |f| {
        let o = (*f as f64 * (l.len() - NEED) as f64 / (frames - 1).max(1) as f64) as usize;
        let (mut re, mut im) = (vec![0f64; N], vec![0f64; N]);
        for i in 0..N {
            let at = o + i * D; let s: f64 = (at..at + D).map(|k| l[k] as f64 + r[k] as f64).sum();
            re[i] = s * (0.5 - 0.5 * (2.0 * PI * i as f64 / N as f64).cos());
        }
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
