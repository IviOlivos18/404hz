//! Piezas de sonido: reproductor de cada plato, filtros, efectos y sampler. Traducción de worklet.js y engine.js.
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// El audio de una canción: entero en `l` y `r` o, si es larga, por pedazos en `far`.
#[derive(Default)]
pub struct Pcm { pub l: Vec<f32>, pub r: Vec<f32>, pub far: Option<Arc<hz404_core::far::Far>> }
impl Pcm {
    pub fn len(&self) -> usize { self.far.as_ref().map_or(self.l.len(), |f| f.len()) }
    /// Una muestra; fuera de la canción, o donde aún no hay nada, silencio.
    #[inline] pub fn at(&self, k: isize) -> S { if k < 0 { return [0.0; 2]; } let k = k as usize; match &self.far { Some(f) => f.get(k).unwrap_or([0.0; 2]), None => match (self.l.get(k), self.r.get(k)) { (Some(l), Some(r)) => [*l, *r], _ => [0.0; 2] } } }
}
pub type S = [f32; 2];

/// Valor que se mueve suave hacia su destino, para que ningún control haga clic.
#[derive(Clone, Copy)]
pub struct Smooth { pub v: f32, pub to: f32, k: f32 }
impl Smooth {
    pub fn new(v: f32, sr: f32, secs: f32) -> Self { Self { v, to: v, k: 1.0 - (-1.0 / (sr * secs)).exp() } }
    #[inline] pub fn next(&mut self) -> f32 { self.v += (self.to - self.v) * self.k; self.v }
    pub fn skip(&mut self, n: usize) -> f32 { self.v += (self.to - self.v) * (1.0 - (1.0 - self.k).powi(n as i32)); self.v }
}

#[derive(Clone, Copy)]
pub enum Shape { LowShelf, Peak, HighShelf, Low, High, AllPass }
#[derive(Clone, Copy, Default)]
pub struct Biquad { b: [f64; 3], a: [f64; 2], z: [[f64; 2]; 2] }
impl Biquad {
    pub fn set(&mut self, shape: Shape, f: f32, q: f32, db: f32, sr: f32) {
        let (f, q, db, sr) = (f as f64, q as f64, db as f64, sr as f64);
        let w = std::f64::consts::TAU * f.clamp(5.0, sr * 0.49) / sr; let (s, c) = w.sin_cos(); let a = 10f64.powf(db / 40.0);
        let al = match shape { Shape::Low | Shape::High => s / (2.0 * 10f64.powf(q / 20.0)), Shape::LowShelf | Shape::HighShelf => s / 2.0 * 2f64.sqrt(), _ => s / (2.0 * q) };
        let k = 2.0 * a.sqrt() * al;
        let (b, a) = match shape {
            Shape::Low => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            Shape::High => ([(1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            Shape::AllPass => ([1.0 - al, -2.0 * c, 1.0 + al], [1.0 + al, -2.0 * c, 1.0 - al]),
            Shape::Peak => ([1.0 + al * a, -2.0 * c, 1.0 - al * a], [1.0 + al / a, -2.0 * c, 1.0 - al / a]),
            Shape::LowShelf => ([a * ((a + 1.0) - (a - 1.0) * c + k), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - k)], [(a + 1.0) + (a - 1.0) * c + k, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - k]),
            Shape::HighShelf => ([a * ((a + 1.0) + (a - 1.0) * c + k), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - k)], [(a + 1.0) - (a - 1.0) * c + k, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - k]),
        };
        self.b = b.map(|x| x / a[0]); self.a = [a[1] / a[0], a[2] / a[0]];
    }
    #[inline] pub fn run(&mut self, x: S) -> S {
        let mut out = [0.0; 2];
        for c in 0..2 {
            let z = &mut self.z[c]; let x = x[c] as f64; let y = self.b[0] * x + z[0];
            z[0] = self.b[1] * x - self.a[0] * y + z[1] + 1e-30; z[1] = self.b[2] * x - self.a[1] * y; out[c] = y as f32;
        }
        out
    }
}

const H: usize = 1024; // salto de grano del bloqueo de tono
const SEARCH: isize = 480; const FINE: isize = 5; const STRIDE: isize = 8; const REF: usize = 64; const MARGIN: isize = SEARCH + FINE;
const CAND: usize = 2 * MARGIN as usize + (REF - 1) * STRIDE as usize + 1;

/// Velocidad variable, scratch, loops exactos a la muestra y bloqueo de tono (WSOLA).
pub struct Player {
    pub pcm: Option<Arc<Pcm>>, pub pos: f64, pub v: f64, pub rate: f64, pub playing: bool, pub scr: bool, pub target: f64, pub lp: Option<(f64, f64)>, pub keylock: bool, pub ended: bool,
    i: usize, gp: isize, gc: isize, grains: bool, silent: bool, wait: bool, beat: u32, jump: bool, o: S, last: S, window: Box<[f32; H]>, reference: [f32; REF], cand: Box<[f32; CAND]>,
}
impl Player {
    pub fn new() -> Self {
        Self { pcm: None, pos: 0.0, v: 0.0, rate: 1.0, playing: false, scr: false, target: 0.0, lp: None, keylock: true, ended: false, i: 0, gp: 0, gc: 0, grains: false, silent: true, wait: false, beat: 0, jump: false, o: [0.0; 2], last: [0.0; 2],
            window: Box::new(std::array::from_fn(|i| 0.5 - 0.5 * (PI * i as f32 / H as f32).cos())), reference: [0.0; REF], cand: Box::new([0.0; CAND]) }
    }
    /// Devuelve el audio anterior, para liberarlo fuera del hilo de sonido.
    pub fn load(&mut self, pcm: Option<Arc<Pcm>>) -> Option<Arc<Pcm>> {
        self.pos = 0.0; self.v = 0.0; self.playing = false; self.scr = false; self.lp = None; self.rate = 1.0; self.cut(); std::mem::replace(&mut self.pcm, pcm)
    }
    pub fn len(&self) -> f64 { self.pcm.as_ref().map_or(0.0, |p| p.len() as f64) }
    fn cut(&mut self) { self.jump = true; self.grains = false; }
    pub fn seek(&mut self, p: f64) { self.pos = p.clamp(0.0, (self.len() - 1.0).max(0.0)); self.cut(); if self.lp.is_some_and(|(s, e)| self.pos < s || self.pos >= e) { self.lp = None; } }
    pub fn shift(&mut self, d: f64) { self.pos = (self.pos + d).max(0.0); self.cut(); }
    pub fn scratch(&mut self, on: bool) { if on && !self.scr { self.target = self.pos; } self.scr = on; }
    pub fn drag(&mut self, d: f64) { self.target = (self.target + d).clamp(0.0, (self.len() - 1.0).max(0.0)); }
    #[inline] fn wrap(lp: Option<(f64, f64)>, k: isize) -> isize {
        match lp { Some((s, e)) if k as f64 >= e && (k as f64) < e + 4.0 * H as f64 => (s + (k as f64 - e) % (e - s)) as isize, _ => k }
    }
    #[inline] fn at(p: &Pcm, lp: Option<(f64, f64)>, k: isize) -> S { p.at(Self::wrap(lp, k)) }
    #[inline] fn hermite(pcm: &Pcm, p: f64) -> S {
        let k = p.floor() as isize; let f = (p - k as f64) as f32; let y = pcm.at(k); if f == 0.0 { return y; } let (x, z, w) = (pcm.at(k - 1), pcm.at(k + 1), pcm.at(k + 2));
        [0, 1].map(|i| { let (a, b, c, d) = (x[i], y[i], z[i], w[i]); let (c1, c2, c3) = ((c - a) / 2.0, a - 2.5 * b + 2.0 * c - d / 2.0, (d - a) / 2.0 + 1.5 * (b - c)); ((c3 * f + c2) * f + c1) * f + b })
    }
    /// Busca cerca de `base` el trozo que mejor continúa la onda que ya suena.
    fn best(&mut self, p: &Pcm, from: isize, base: isize) -> isize {
        let lp = self.lp; let mono = |k| { let s = Self::at(p, lp, k); s[0] + s[1] };
        for i in 0..REF { self.reference[i] = mono(from + i as isize * STRIDE); }
        for i in 0..CAND { self.cand[i] = mono(base - MARGIN + i as isize); }
        let score = |d: isize| { let (mut xy, mut yy) = (0f32, 1e-9f32); let mut o = (MARGIN + d) as usize; for i in 0..REF { let y = self.cand[o]; xy += self.reference[i] * y; yy += y * y; o += STRIDE as usize; } xy / yy.sqrt() };
        let (mut best, mut bs) = (0, score(0));
        for d in (-SEARCH..=SEARCH).step_by(6) { let s = score(d); if s > bs { bs = s; best = d; } }
        let mid = best; for d in mid - FINE..=mid + FINE { let s = score(d); if s > bs { bs = s; best = d; } }
        base + best
    }
    #[inline] pub fn next(&mut self, p: &Pcm) -> S {
        let tv = if self.scr { ((self.target - self.pos) / 800.0).clamp(-10.0, 10.0) } else if self.playing { self.rate } else { 0.0 };
        self.v += (tv - self.v) * if self.scr { 0.005 } else { 0.02 }; if !self.scr && (tv - self.v).abs() < 1e-4 { self.v = tv; }
        let silent = self.v == 0.0 || (self.scr && self.v.abs() < 1e-3); if silent != self.silent { self.silent = silent; self.jump = true; }
        // Si el pedazo aún no está, la aguja espera en su sitio en vez de saltárselo.
        if let Some(f) = &p.far { self.beat = self.beat.wrapping_add(1); let k = self.pos.max(0.0) as usize; if self.jump || self.beat & 511 == 0 { f.touch(k); } let wait = !silent && !f.ready(k); if wait != self.wait { self.wait = wait; self.jump = true; } } else { self.wait = false; }
        let mut s = [0.0; 2];
        if !silent && !self.wait {
            let g = self.keylock && !self.scr && self.playing && self.v == self.rate && (self.v - 1.0).abs() > 5e-4;
            if g != self.grains { self.grains = g; self.jump = true; self.gc = self.pos as isize; self.gp = self.gc - H as isize; self.i = 0; }
            if g {
                if self.i >= H { self.gp = self.gc; self.gc = self.best(p, self.gp + H as isize, self.pos as isize); self.i = 0; }
                let w = self.window[self.i]; let a = Self::at(p, self.lp, self.gp + (H + self.i) as isize); let b = Self::at(p, self.lp, self.gc + self.i as isize);
                s = [a[0] * (1.0 - w) + b[0] * w, a[1] * (1.0 - w) + b[1] * w]; self.i += 1;
            } else { s = Self::hermite(p, self.pos); }
        }
        // Anti-clic: absorbe cualquier salto brusco con una caída corta.
        if self.jump { self.o = [self.last[0] - s[0], self.last[1] - s[1]]; self.jump = false; }
        for c in 0..2 { s[c] += self.o[c]; self.o[c] *= 0.992; if self.o[c].abs() < 1e-9 { self.o[c] = 0.0; } } self.last = s;
        if !self.wait { self.pos += self.v; }
        if let Some((a, e)) = self.lp && !self.scr && self.pos >= e { self.pos = a + (self.pos - a) % (e - a); if !self.grains { self.jump = true; } }
        self.pos = self.pos.max(0.0); let n = p.len() as f64; if self.pos >= n && self.playing && !self.scr { self.pos = n; self.playing = false; self.ended = true; }
        s
    }
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum FxKind { Echo, Reverb, Flanger, Gate, Phaser, Dist, Robot }
impl FxKind {
    pub const ALL: [(FxKind, &str); 7] = [(Self::Echo, "Eco"), (Self::Reverb, "Reverb"), (Self::Flanger, "Flanger"), (Self::Gate, "Gate"), (Self::Phaser, "Phaser"), (Self::Dist, "Distorsión"), (Self::Robot, "Robot")];
    pub fn name(self) -> &'static str { Self::ALL.iter().find(|x| x.0 == self).unwrap().1 }
}
#[derive(Clone, Copy)]
pub struct FxSet { pub kind: FxKind, pub on: bool, pub amt: f32, pub beats: f32 }
impl Default for FxSet { fn default() -> Self { Self { kind: FxKind::Echo, on: false, amt: 0.5, beats: 0.5 } } }

struct Line { d: Vec<S>, w: usize }
impl Line {
    fn new(n: usize) -> Self { Self { d: vec![[0.0; 2]; n.next_power_of_two()], w: 0 } }
    #[inline] fn push(&mut self, x: S) { self.w = (self.w + 1) & (self.d.len() - 1); self.d[self.w] = x; }
    #[inline] fn read(&self, t: f32) -> S { let m = self.d.len() - 1; let i = t as usize; let f = t - i as f32; let a = self.d[(self.w + self.d.len() - i) & m]; let b = self.d[(self.w + self.d.len() - i - 1) & m]; [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f] }
}
/// Todos los efectos están siempre conectados; cada uno tiene su nivel, así las colas se apagan solas al quitarlos.
pub struct Fx {
    pub set: FxSet, sr: f32, lv: [Smooth; 7], gate: Smooth, fb: Smooth, time: Smooth, echo: Line, tone: Biquad, combs: Vec<(Line, f32, S)>, aps: Vec<(Line, f32)>, flange: Line, stages: [Biquad; 4], t: f32, awake: usize,
}
impl Fx {
    pub fn new(sr: f32) -> Self {
        let mut tone = Biquad::default(); tone.set(Shape::High, 250.0, 0.0, 0.0, sr); let k = sr / 44100.0;
        Self { set: FxSet::default(), sr, lv: [Smooth::new(0.0, sr, 0.012); 7], gate: Smooth::new(1.0, sr, 0.004), fb: Smooth::new(0.5, sr, 0.012), time: Smooth::new(0.25 * sr, sr, 0.05), echo: Line::new((sr * 4.1) as usize), tone,
            combs: [1557.0, 1617.0, 1491.0, 1422.0, 1277.0, 1356.0].iter().map(|n| (Line::new(4096), n * k, [0.0; 2])).collect(), aps: [225.0, 556.0, 441.0].iter().map(|n| (Line::new(2048), n * k)).collect(),
            flange: Line::new((sr * 0.05) as usize), stages: [Biquad::default(); 4], t: 0.0, awake: 0 }
    }
    /// `beat` = segundos por pulso; `phase` = posición en pulsos.
    pub fn tick(&mut self, beat: f32, phase: f64) {
        let s = self.set; for (i, (k, _)) in FxKind::ALL.iter().enumerate() { self.lv[i].to = if s.on && s.kind == *k { s.amt } else { 0.0 }; }
        self.fb.to = 0.3 + 0.45 * s.amt; self.time.to = (s.beats * beat).min(3.9) * self.sr;
        let dry = 1.0 - 0.9 * self.lv[5].to.max(self.lv[6].to); let cut = s.on && s.kind == FxKind::Gate && (phase / s.beats as f64).rem_euclid(1.0) > 0.5; self.gate.to = if cut { 1.0 - s.amt } else { dry };
        if self.lv[4].to > 0.0 || self.lv[4].v > 1e-4 { let d = 2f32.powf(1.5 * (TAU * 0.35 * self.t).sin()); for (b, f) in self.stages.iter_mut().zip([400.0, 700.0, 1100.0, 1700.0]) { b.set(Shape::AllPass, f * d, 0.7, 0.0, self.sr); } }
        if s.on { self.awake = (self.sr * 12.0) as usize; }
    }
    #[inline] pub fn run(&mut self, x: S) -> S {
        let g = self.gate.next(); let mut out = [x[0] * g, x[1] * g]; if self.awake == 0 { return out; } self.awake -= 1; self.t += 1.0 / self.sr; if self.t > 2000.0 { self.t -= 2000.0; }
        let lv: [f32; 7] = std::array::from_fn(|i| self.lv[i].next());
        let e = self.tone.run(self.echo.read(self.time.next())); let fb = self.fb.next(); self.echo.push([x[0] * lv[0] + e[0] * fb, x[1] * lv[0] + e[1] * fb]);
        let mut rv = [0f32; 2]; let send = lv[1] * 0.16;
        for (i, (line, n, lp)) in self.combs.iter_mut().enumerate() { let y = line.read(*n); for c in 0..2 { lp[c] += 0.72 * (y[c] - lp[c]); rv[c] += if (i + c) % 2 == 0 { y[c] } else { -y[c] }; } line.push([x[0] * send + lp[0] * 0.86, x[1] * send + lp[1] * 0.86]); }
        for (line, n) in &mut self.aps { let y = line.read(*n); let w = [rv[0] + y[0] * 0.5, rv[1] + y[1] * 0.5]; line.push(w); rv = [y[0] - w[0] * 0.5, y[1] - w[1] * 0.5]; }
        let f = self.flange.read((0.003 + 0.0022 * (TAU * 0.25 * self.t).sin()) * self.sr); self.flange.push([x[0] * lv[2] + f[0] * 0.6, x[1] * lv[2] + f[1] * 0.6]);
        let mut ph = [0.0; 2]; if lv[4] > 1e-4 { ph = [x[0] * lv[4], x[1] * lv[4]]; for b in &mut self.stages { ph = b.run(ph); } }
        let ring = (TAU * 90.0 * self.t).sin() * lv[6] * 1.6;
        for c in 0..2 { out[c] += e[c] + rv[c] + f[c] + ph[c] + (x[c] * lv[5] * 14.0).tanh() * 0.5 + x[c] * ring; }
        out
    }
}

/// Ritmo corto con acordes, pasado por una cadena de efectos: para oírlos antes de usarlos.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn demo(l: &[(FxKind, f32)], sr: f32) -> Pcm {
    let beat = 0.5f32; let n = (sr * 6.0) as usize; let mut x = vec![0.0f32; n]; let mut put = |s: Vec<f32>, at: f32, g: f32| for (o, v) in x[((at * beat * sr) as usize).min(n)..].iter_mut().zip(s) { *o += v * g; };
    for b in 0..8 { let b = b as f32; put(pad(0, sr), b, 0.55); if b as usize % 2 == 1 { put(pad(1, sr), b, 0.4); } put(pad(3, sr), b + 0.5, 0.14); }
    for (b, c) in [(0.0, [220.0, 261.6, 329.6]), (1.5, [220.0, 261.6, 329.6]), (3.0, [174.6, 220.0, 261.6]), (4.0, [196.0, 246.9, 293.7]), (5.5, [196.0, 246.9, 293.7]), (7.0, [164.8, 207.7, 246.9])] { let s = (0..(sr * 0.45) as usize).map(|i| { let t = i as f32 / sr; c.iter().map(|f| (1..6).map(|h| (TAU * f * h as f32 * t).sin() / h as f32).sum::<f32>()).sum::<f32>() * (-t * 7.0).exp() * (t * 400.0).min(1.0) }).collect(); put(s, b, 0.09); }
    let mut fx: Vec<Fx> = l.iter().map(|(kind, amt)| { let mut f = Fx::new(sr); f.set = FxSet { kind: *kind, amt: *amt, on: true, beats: 0.5 }; f }).collect(); let (mut a, mut b) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for (i, v) in x.iter().enumerate() { if i % 32 == 0 { for f in &mut fx { f.tick(beat, (i as f32 / sr / beat) as f64); } } let mut s = [*v; 2]; for f in &mut fx { s = f.run(s); } let g = ((n - i) as f32 / (sr * 0.5)).min(1.0); a.push(s[0] * g); b.push(s[1] * g); }
    let top = a.iter().chain(&b).fold(0.01f32, |t, x| t.max(x.abs())); let g = 0.7 / top; for v in a.iter_mut().chain(&mut b) { *v *= g; } Pcm { l: a, r: b, far: None }
}
/// Limitador del master: umbral −3 dB, relación 20:1, y tope duro por si acaso.
pub struct Limiter { env: f32, up: f32, down: f32 }
impl Limiter {
    pub fn new(sr: f32) -> Self { Self { env: 0.0, up: 1.0 - (-1.0 / (sr * 0.002)).exp(), down: 1.0 - (-1.0 / (sr * 0.12)).exp() } }
    #[inline] pub fn run(&mut self, x: S) -> S {
        let p = x[0].abs().max(x[1].abs()); self.env += (p - self.env) * if p > self.env { self.up } else { self.down };
        let g = if self.env > 0.708 { (self.env / 0.708).powf(-0.95) } else { 1.0 }; [(x[0] * g).clamp(-1.0, 1.0), (x[1] * g).clamp(-1.0, 1.0)]
    }
}

pub const PACKS: [(&str, &str, [&str; 8]); 6] = [("Cabina", "Golpes y efectos para cualquier sesión", ["Bombo", "Caja", "Palmas", "Platillo", "Bocina", "Sirena", "Láser", "Subida"]), ("Barrio", "Percusión latina: congas, cencerro, güiro y clave", ["Conga", "Tumba", "Slap", "Timbal", "Cencerro", "Clave", "Güiro", "Maraca"]), ("Recreativa", "Pitidos cuadrados de ocho bits", ["Moneda", "Salto", "Golpe", "Explosión", "Arpegio", "Alarma", "Caída", "Energía"]),
    ("Batería", "Caja de ritmos: graves largos y platillos secos", ["Bombo largo", "Caja seca", "Platillo", "Platillo abierto", "Tom", "Aro", "Palmada", "Cencerro"]), ("Transiciones", "Para pasar de una canción a otra", ["Impacto", "Bajada", "Barrido", "Subida corta", "Al revés", "Redoble", "Freno", "Caída grave"]), ("Fiesta", "Para animar a la gente", ["Bocina doble", "Bocina triple", "Silbato", "Campana", "Rebobinar", "Aplausos", "Patrulla", "Cuenta 4"])];
/// Sitio de cada sección de fábrica. El 3 es «Mis sonidos» desde la primera versión, y del 8 en adelante van las del usuario.
pub const BLOCKS: [usize; 6] = [0, 1, 2, 4, 5, 6];
pub const MINE: usize = 3; pub const FIRST: usize = 8; pub const LAST: usize = 32;
/// Sección de fábrica de un sitio.
pub fn pack(block: usize) -> Option<&'static (&'static str, &'static str, [&'static str; 8])> { BLOCKS.iter().position(|b| *b == block).map(|i| &PACKS[i]) }
fn more(j: usize, sr: f32) -> Vec<f32> {
    let mut seed = 0x51F1u32.wrapping_add(j as u32 * 6977) | 1; let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed as f32 / u32::MAX as f32 * 2.0 - 1.0 };
    let dur = [1.2, 0.35, 0.09, 0.5, 0.5, 0.12, 0.5, 0.6, 3.0, 4.0, 1.4, 2.0, 2.0, 2.0, 1.2, 2.2, 1.1, 1.3, 0.9, 2.2, 1.0, 3.0, 2.4, 2.0][j]; let sin = |f: f32, s: f32| (TAU * f * s).sin(); let sq = |f: f32, s: f32| 0.3 * (TAU * f * s).sin().signum(); let n = (dur * sr) as usize;
    let horn = |s: f32, a: f32, b: f32| if s < a || s > b { 0.0 } else { let t = s - a; 0.2 * [1.0, 1.012, 1.5, 2.01].iter().map(|k| (TAU * 311.0 * k * (t - 0.02 * (-t * 25.0).exp())).sin().signum()).sum::<f32>() * ((b - s) * 40.0).min(1.0) };
    // `z`: ruido filtrado; `e`: fuerza de los aplausos; `p`: vuelta de la onda cuando cambia el tono.
    let (mut z, mut e, mut p) = (0.0f32, 0.0f32, 0.0f32); let step = 48000.0 / sr;
    (0..n).map(|k| {
        let s = k as f32 / sr; let u = s / dur; let w = rnd(); let mut low = |c: f32| { z += (c * step).min(1.0) * (w - z); z };
        let x = match j {
            0 => 0.95 * (TAU * (48.0 * s + 5.0 * (1.0 - (-s * 45.0).exp()))).sin() * (-s * 3.2).exp(), 1 => 0.55 * w * (-s * 20.0).exp() + 0.45 * sin(185.0, s) * (-s * 14.0).exp() + 0.25 * sin(330.0, s) * (-s * 22.0).exp(),
            2 => 0.6 * (w - low(0.35)) * (-s * 55.0).exp(), 3 => 0.5 * (w - low(0.35)) * (-s * 7.0).exp(), 4 => 0.85 * (TAU * (95.0 * s + 1.2 * (1.0 - (-s * 40.0).exp()))).sin() * (-s * 6.5).exp(), 5 => 0.6 * (sin(1700.0, s) + 0.6 * sin(820.0, s)) * (-s * 60.0).exp(),
            6 => 0.9 * (w - low(0.12)) * if s < 0.036 { 1.0 - (s * 83.0).fract() } else { 0.7 * (-(s - 0.036) * 11.0).exp() }, 7 => (sq(540.0, s) + sq(800.0, s)) * (-s * 7.0).exp(),
            8 => 0.8 * (TAU * (38.0 * s + 4.0 * (1.0 - (-s * 14.0).exp()))).sin() * (-s * 1.6).exp() + 1.6 * low(0.08) * (-s * 2.2).exp(), 9 => 1.4 * low(0.6 * (-s * 1.1).exp() + 0.01) * (1.0 - u) + 0.12 * (TAU * (1400.0 * (1.0 - (-s * 0.8).exp()))).sin() * (1.0 - u),
            10 => { let a = (std::f32::consts::PI * u).sin().powi(2); 1.1 * low(0.03 + 0.5 * a) * a } 11 => (0.35 * w + 0.3 * (TAU * (200.0 * s + 400.0 * s * s)).sin()) * u.powf(1.5), 12 => 0.7 * (w - low(0.3)) * u.powi(3),
            13 => { let v = 8.0 + 12.0 * s; let t = (8.0 * s + 6.0 * s * s).fract() / v; (0.6 * w + 0.5 * sin(190.0, t)) * (-t * 30.0).exp() * (0.35 + 0.3 * s) } 14 => { let t = s - s * s / (2.0 * dur); (sq(220.0, t) + sq(277.2, t) + sq(329.6, t)) * 0.7 * (1.0 - u).powf(0.3) }
            15 => 0.9 * (TAU * (26.0 * s + 80.0 * (1.0 - (-s * 1.4).exp()))).sin() * (1.0 - u).powf(0.5), 16 => horn(s, 0.0, 0.25) + horn(s, 0.35, dur), 17 => horn(s, 0.0, 0.16) + horn(s, 0.24, 0.4) + horn(s, 0.48, dur),
            18 => (0.4 * (TAU * 2350.0 * s + 2.5 * sin(28.0, s)).sin() + 0.05 * w) * (s * 40.0).min(1.0) * ((dur - s) * 20.0).min(1.0), 19 => [(1.0, 0.4, 1.6), (2.0, 0.25, 2.4), (2.76, 0.2, 3.4), (5.4, 0.1, 6.0)].iter().map(|(f, a, k)| a * sin(784.0 * f, s) * (-s * k).exp()).sum(),
            20 => (sq(1.0, 250.0 * s + 900.0 * s * s) + 0.5 * (w - low(0.2)) * (1.0 - (s * 14.0).fract())) * (1.0 - u).powf(0.4), 21 => { e *= 1.0 - 0.0016 * step; if rnd() > 1.0 - 0.012 * step { e = (e + 0.3).min(1.0); } 0.6 * (w - low(0.15)) * e * (s * 3.0).min(1.0) * ((dur - s) * 1.2).min(1.0) }
            22 => { p += if (s / 0.3) as usize % 2 == 0 { 660.0 } else { 880.0 } / sr; 0.3 * ((TAU * p).sin() + 0.4 * (TAU * p).sin().signum()) } _ => { let t = s % 0.5; if t < 0.1 { 0.5 * sin(if s < 1.5 { 880.0 } else { 1318.5 }, t) * ((0.1 - t) * 60.0).min(1.0) } else { 0.0 } }
        };
        x * ((n - k) as f32 / 200.0).min(1.0)
    }).collect()
}
/// Sonidos del sampler, generados por fórmula: son propios.
pub fn pad(i: usize, sr: f32) -> Vec<f32> {
    if i >= 32 { return more(i - 32, sr); } if i >= 24 { return vec![]; }
    let mut seed = 0x9E37u32.wrapping_add(i as u32 * 7919) | 1; let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed as f32 / u32::MAX as f32 * 2.0 - 1.0 };
    let dur = [0.5, 0.3, 0.35, 1.4, 1.1, 2.0, 0.45, 4.0, 0.4, 0.5, 0.2, 0.45, 0.4, 0.14, 0.42, 0.12, 0.45, 0.25, 0.3, 1.0, 0.7, 0.9, 0.9, 1.2][i]; let sin = |f: f32, s: f32| (TAU * f * s).sin(); let sq = |f: f32, s: f32| 0.3 * (TAU * f * s).sin().signum(); let drum = |f: f32, d: f32, k: f32, s: f32| (TAU * (f * s + d * (1.0 - (-s * 40.0).exp()))).sin() * (-s * k).exp(); let n = (dur * sr) as usize;
    (0..n).map(|k| {
        let s = k as f32 / sr;
        let x = match i {
            0 => (TAU * (46.0 * s + 6.0 * (1.0 - (-s * 30.0).exp()))).sin() * (-s * 6.0).exp(),
            1 => (0.6 * rnd() + 0.5 * (TAU * 190.0 * s).sin()) * (-s * 17.0).exp(),
            2 => 0.8 * rnd() * if s < 0.03 { 1.0 - (s * 100.0).fract() } else { (-(s - 0.03) * 18.0).exp() },
            3 => 0.45 * (rnd() - 0.3 * rnd()) * (-s * 3.2).exp(),
            4 => 0.22 * [1.0, 1.012, 1.5, 2.01].iter().map(|k| (TAU * 311.0 * k * (s - 0.02 * (-s * 25.0).exp())).sin().signum()).sum::<f32>() * ((1.1 - s) * 6.0).min(1.0),
            5 => 0.4 * (TAU * 800.0 * s - 90.0 * (TAU * 1.5 * s).cos()).sin() * ((2.0 - s) * 4.0).min(1.0),
            6 => 0.5 * (TAU * 260.0 * (1.0 - (-s * 13.0).exp()) + TAU * 90.0 * s).sin() * (-s * 6.0).exp(),
            8 => 0.8 * drum(190.0, 0.6, 11.0, s), 9 => 0.9 * drum(125.0, 0.7, 9.0, s), 10 => (0.5 * rnd() + 0.6 * sin(310.0, s)) * (-s * 32.0).exp(),
            11 => (0.12 * rnd() + 0.6 * sin(265.0, s) + 0.3 * sin(431.0, s)) * (-s * 12.0).exp(), 12 => (sq(562.0, s) + sq(845.0, s)) * 0.9 * (-s * 13.0).exp(), 13 => 0.8 * sin(2480.0, s) * (-s * 38.0).exp(),
            14 => 0.5 * rnd() * if (s * 62.0).fract() < 0.35 { 1.0 } else { 0.05 } * (s * 12.0).min(1.0) * ((0.42 - s) * 12.0).min(1.0), 15 => 0.45 * rnd() * (-((s - 0.03) * 45.0).powi(2)).exp(),
            16 => sq(if s < 0.08 { 880.0 } else { 1318.0 }, s) * (-s * 5.0).exp(), 17 => sq(260.0 + 1100.0 * s, s) * (1.0 - s * 4.0), 18 => 0.6 * rnd().signum() * (-s * 14.0).exp(), 19 => 0.6 * rnd() * (-s * 4.0).exp(),
            20 => sq([392.0, 494.0, 587.0, 784.0][(s * 16.0) as usize % 4], s) * (1.0 - s / 0.7), 21 => sq(if (s * 6.0).fract() < 0.5 { 620.0 } else { 830.0 }, s), 22 => sq(900.0 - 420.0 * s, s) * (1.0 - s / 0.9), 23 => sq(150.0 + 380.0 * s, s) * (s * 3.0).min(1.0),
            _ => (0.3 * rnd() + 0.25 * (TAU * (180.0 * s + 1720.0 * s * s / 8.0)).sin()) * (s / 4.0).powf(1.7),
        };
        x * ((n - k) as f32 / 200.0).min(1.0)
    }).collect()
}
