//! Mesa completa: recibe órdenes, produce master y cascos. No sabe nada de tarjetas de sonido, así se puede probar sola.
use crate::dsp::*;
use crossbeam_queue::ArrayQueue;
use std::sync::{Arc, atomic::{AtomicU32, AtomicBool, AtomicU64, Ordering::Relaxed}};
use std::time::Instant;

/// La canción que entra en el mismo plato: de `at` a `at + len` de la que suena, empezando en `start` y avanzando `k` muestras por cada una.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Blend { pub at: f64, pub len: f64, pub start: f64, pub k: f64 }
impl Blend {
    /// Volumen de la que sale y de la que entra; las dos van enteras a la mitad, como con el crossfader.
    pub fn gains(&self, pos: f64) -> (f32, f32) { let x = ((pos - self.at) / self.len.max(1.0)).clamp(0.0, 1.0) as f32; let h = std::f32::consts::PI; (((x - 0.5).max(0.0) * h).cos(), ((0.5 - x).max(0.0) * h).cos()) }
    pub fn map(&self, pos: f64) -> f64 { self.start + (pos - self.at) * self.k }
    /// Justo al final: la ventana va unas milésimas por delante del sonido, y el relevo aún puede no haber llegado.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn closing(&self, pos: f64, sr: f64) -> bool { let e = self.at + self.len; pos >= e && pos < e + sr * 0.5 }
    pub fn holds(&self, pos: f64) -> bool { pos >= self.at && pos < self.at + self.len }
}
pub enum Cmd {
    /// Deja lista la canción que entra en este plato (audio, BPM y primer tiempo), o la quita.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Next(usize, Option<(Arc<Pcm>, f64, f64, Blend)>),
    Shift(usize, f64),
    Load(usize, Arc<Pcm>, f64, f64), Grid(usize, f64, f64), Play(usize, bool), Seek(usize, f64), Scratch(usize, bool), Drag(usize, f64), Loop(usize, Option<(f64, f64)>),
    Pitch(usize, f64), /// Sync a mano: iguala el tempo, y el pulso solo si se pulsa con los dos platos sonando. No mueve una canción al reproducirla.
    Sync(usize, bool), /// Sync de Automix: además la cuadra con la otra, siempre.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Match(usize), KeyLock(usize, bool), Nudge(usize, f64), /// Como el empujón, pero cuenta todo lo que se pide: para cuadrar a mano con el ratón.
    Slide(usize, f64), Hold(usize, f64), Trim(usize, f32), Eq(usize, usize, f32), Filter(usize, f32), Vol(usize, f32), Pfl(usize, bool), Fx(usize, FxSet),
    Cross(f32), Master(f32), CueMix(f32), CueVol(f32), PadVol(f32), Pad(usize), /// Sonido propio para un pad, o `None` para volver al suyo.
    PadSet(usize, Option<Arc<Pcm>>), StopPads, /// Muestra de un efecto, o `None` para callarla. Se calla sola en cuanto suena un plato.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Demo(Option<Arc<Pcm>>),
    /// Efecto en el master, corte del crossfader, silencio al ir atrás, copiar un plato en el otro y ensayo aparte.
    FxSlot(usize, usize, FxSet), Roll(usize, Option<(f64, f64)>), MasterFx(FxSet), Cut(bool), MuteBack(usize, bool), Double(usize), Sandbox(bool),
}

#[derive(Default)]
pub struct F(AtomicU64);
impl F { pub fn get(&self) -> f64 { f64::from_bits(self.0.load(Relaxed)) } pub fn set(&self, v: f64) { self.0.store(v.to_bits(), Relaxed) } }
#[derive(Default)]
pub struct DeckState { pub pos: F, pub at: F, pub v: F, pub rate: F, pub level: F, pub loop_s: F, pub loop_e: F, pub playing: AtomicBool, pub synced: AtomicBool, /// Cuántas veces la canción que entraba se quedó con el plato.
    pub turn: AtomicU64 }
/// Lo que la interfaz puede leer sin parar el sonido.
pub struct Shared { pub deck: [DeckState; 2], pub live: [DeckState; 2], pub level: F, pub load: F, pub epoch: Instant, pub cmds: ArrayQueue<Cmd>, pub trash: ArrayQueue<Arc<Pcm>>, pub rec: ArrayQueue<S>, /// Lo último que sonó en la mezcla, ya con ecualizador, efectos y samplers, antes del volumen general: con esto se mueven los visuales.
    pub air: Vec<AtomicU32>, pub air_at: std::sync::atomic::AtomicUsize, /// Suena la muestra de un efecto.
    pub demo: AtomicBool, pub recording: AtomicBool, pub lost: AtomicBool }
pub const AIR: usize = 8192;
impl Shared {
    /// Copia lo que se acaba de oír, de lo más viejo a lo más nuevo.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn heard(&self, to: &mut [f32]) { let at = self.air_at.load(std::sync::atomic::Ordering::Acquire).wrapping_sub(to.len()); for (i, x) in to.iter_mut().enumerate() { *x = f32::from_bits(self.air[at.wrapping_add(i) % AIR].load(Relaxed)); } }
    pub fn new() -> Arc<Self> { Arc::new(Self { deck: Default::default(), live: Default::default(), level: F::default(), load: F::default(), epoch: Instant::now(), cmds: ArrayQueue::new(1024), trash: ArrayQueue::new(64), rec: ArrayQueue::new(1 << 18), recording: false.into(), air: (0..AIR).map(|_| AtomicU32::new(0)).collect(), air_at: Default::default(), demo: false.into(), lost: false.into() }) }
    pub fn send(&self, c: Cmd) { if self.cmds.push(c).is_err() { eprintln!("la cola de órdenes está llena"); } }
    /// Posición estimada ahora mismo, entre dos bloques de audio.
    pub fn pos(&self, d: usize, sr: f64) -> f64 { let s = &self.deck[d]; let dt = (self.epoch.elapsed().as_secs_f64() - s.at.get()).clamp(0.0, 0.05); (s.pos.get() + dt * s.v.get() * sr).max(0.0) }
}

/// Segundo reproductor del plato: comparte ecualizador, efectos y volumen con el primero.
struct Next { p: Player, bpm: f64, first: f64, b: Blend, armed: bool, on: bool, out: Smooth, into: Smooth, turned: bool }
struct Channel {
    nx: Next,
    p: Player, bpm: f64, first: f64, pitch: f64, sync: bool, synced: Option<f64>, hold: f64, sent: f64, /// Empujón del plato: muestras que faltan por adelantar y desfase elegido, en tiempos, para que Sync lo respete.
    push: f64, off: f64, /// Sync a mano: `free` toma como bueno el desfase que haya; `snap`, cuadrar una sola vez. `auto` es el de Automix.
    free: bool, snap: bool, auto: bool,
    trim: Smooth, eq: [Smooth; 3], eqf: [Biquad; 3], lp: Smooth, hp: Smooth, lpf: Biquad, hpf: Biquad, fx: Fx, more: [Fx; 2], slip: Option<f64>, vol: Smooth, xf: Smooth, pfl: Smooth, peak: f32, mute: bool, back: Smooth,
}
impl Channel {
    fn new(sr: f32) -> Self {
        let g = |v| Smooth::new(v, sr, 0.012);
        let mut c = Self { nx: Next { p: Player::new(), bpm: 120.0, first: 0.0, b: Blend::default(), armed: false, on: false, out: g(1.0), into: g(0.0), turned: false }, p: Player::new(), bpm: 120.0, first: 0.0, pitch: 0.0, sync: false, synced: None, hold: 0.0, sent: 1.0, push: 0.0, off: 0.0, free: true, snap: false, auto: false, trim: g(1.0), eq: [g(0.0); 3], eqf: [Biquad::default(); 3], lp: g(20000f32.ln()), hp: g(10f32.ln()), lpf: Biquad::default(), hpf: Biquad::default(), fx: Fx::new(sr), more: [Fx::new(sr), Fx::new(sr)], slip: None, vol: g(1.0), xf: g(1.0), pfl: g(0.0), peak: 0.0, mute: false, back: g(1.0) };
        c.tune(sr, 1); c
    }
    /// Sigue sonando justo donde va el otro. Devuelve el audio que tenía.
    fn twin(&mut self, o: &Channel) -> Option<Arc<Pcm>> { let old = self.p.load(o.p.pcm.clone()); (self.p.pos, self.p.v, self.p.rate, self.p.playing, self.p.lp, self.p.keylock) = (o.p.pos, o.p.v, o.p.rate, o.p.playing, o.p.lp, o.p.keylock); (self.bpm, self.first, self.pitch, self.sync, self.synced, self.hold, self.sent) = (o.bpm, o.first, o.rate() - 1.0, false, None, 0.0, o.sent); old }
    /// Además, con todos sus controles.
    fn same(&mut self, o: &Channel) -> Option<Arc<Pcm>> { let old = self.twin(o); (self.pitch, self.sync, self.synced, self.auto, self.free, self.snap) = (o.pitch, o.sync, o.synced, o.auto, true, false); (self.trim, self.eq, self.eqf, self.lp, self.hp, self.lpf, self.hpf, self.vol, self.xf) = (o.trim, o.eq, o.eqf, o.lp, o.hp, o.lpf, o.hpf, o.vol, o.xf); (self.pfl.to, self.pfl.v, self.mute, self.back) = (0.0, 0.0, o.mute, o.back); self.fx.set = o.fx.set; for i in 0..2 { self.more[i].set = o.more[i].set; } old }
    /// Quita la canción que entraba y devuelve su audio.
    fn alone(&mut self) -> Option<Arc<Pcm>> { let n = &mut self.nx; (n.armed, n.on, n.out.v, n.out.to, n.into.v, n.into.to) = (false, false, 1.0, 1.0, 0.0, 0.0); n.p.load(None) }
    /// Tras un salto a mano más allá de la mezcla, no se cambia de canción de golpe.
    fn past(&mut self) { if self.p.pos >= self.nx.b.at + self.nx.b.len { self.nx.armed = false; } }
    /// Lleva la que entra atada a la que suena, y al final de la mezcla le da el plato.
    fn blend(&mut self) {
        let (n, p) = (&mut self.nx, &mut self.p); let b = n.b; if n.armed && n.on && !p.scr && p.pos >= b.at + b.len {
            std::mem::swap(p, &mut n.p); let v = self.synced.unwrap_or(1.0 + self.pitch) * b.k; if self.synced.is_some() { self.synced = Some(v); } self.pitch = v - 1.0; self.sent *= b.k; (self.bpm, self.first, self.slip, self.push, self.free, self.snap) = (n.bpm, n.first, None, 0.0, true, false);
            (n.armed, n.on, n.turned, n.out.v, n.out.to, n.into.v, n.into.to) = (false, false, true, 1.0, 1.0, 0.0, 0.0); return;
        }
        if n.armed && b.holds(p.pos) {
            let want = b.map(p.pos); if !n.on { n.on = true; n.p.seek(want); n.p.v = p.v * b.k; } (n.p.rate, n.p.playing, n.p.keylock, n.p.scr, n.p.target) = (p.rate * b.k, p.playing, p.keylock, p.scr, b.map(p.target)); if (want - n.p.pos).abs() < 64.0 { n.p.pos = want; } else { n.p.seek(want); } (n.out.to, n.into.to) = b.gains(p.pos);
        } else { (n.out.to, n.into.to) = (1.0, 0.0); if n.on && n.into.v < 1e-3 { n.on = false; n.p.playing = false; } }
    }
    fn beat(&self, sr: f64) -> f64 { 60.0 / self.bpm.max(1.0) * sr }
    fn beat_pos(&self, sr: f64) -> f64 { (self.p.pos - self.first) / self.beat(sr) }
    fn rate(&self) -> f64 { self.synced.unwrap_or(1.0 + self.pitch) }
    fn tune(&mut self, sr: f32, n: usize) {
        for (i, (shape, f, q)) in [(Shape::LowShelf, 220.0, 1.0), (Shape::Peak, 1000.0, 0.6), (Shape::HighShelf, 3800.0, 1.0)].into_iter().enumerate() { let db = self.eq[i].skip(n); self.eqf[i].set(shape, f, q, db, sr); }
        let (l, h) = (self.lp.skip(n).exp(), self.hp.skip(n).exp()); self.lpf.set(Shape::Low, l, 2.0, 0.0, sr); self.hpf.set(Shape::High, h, 2.0, 0.0, sr);
    }
}
struct Voice { pad: usize, at: usize, trial: bool }

/// `ch` son los platos que se manejan. En Sandbox son los de ensayo y los del público pasan a `live`.
pub struct Mixer { live: [Channel; 2], sandbox: bool, t_master: Smooth, t_pad: Smooth, solo: Smooth, mfx: Fx, cut: bool, cross: f32, pub sr: f64, sh: Arc<Shared>, ch: [Channel; 2], master: Smooth, limit: Limiter, cue_a: Smooth, cue_b: Smooth, cue_vol: Smooth, pads: Vec<Vec<f32>>, own: [Option<Arc<Pcm>>; crate::dsp::LAST * 8], voices: Vec<Voice>, demo: Option<(Arc<Pcm>, usize)>, pad_vol: Smooth, since: usize, peak: f32, /// Cada plato por separado, antes de su fader: para un mezclador externo.
    pub tap: [Vec<S>; 2] }
const STEP: usize = 32;
/// Cada cuántas muestras se ajusta la velocidad, y cuánto puede cambiarla el plato: un 4 % apenas se nota.
const EVERY: usize = 768; const NUDGE: f64 = 0.04;
impl Mixer {
    pub fn new(sr: f64, sh: Arc<Shared>) -> Self {
        let s = sr as f32; let g = |v| Smooth::new(v, s, 0.012);
        Self { live: [Channel::new(s), Channel::new(s)], sandbox: false, t_master: g(1.0), t_pad: g(0.7), solo: g(0.0), mfx: Fx::new(s), cut: false, cross: 0.5, sr, sh, ch: [Channel::new(s), Channel::new(s)], master: g(1.0), limit: Limiter::new(s), cue_a: g(1.0), cue_b: g(0.0), cue_vol: g(0.8), pads: (0..56).map(|i| pad(i, s)).collect(), own: [const { None }; crate::dsp::LAST * 8], voices: Vec::with_capacity(32), demo: None, pad_vol: g(0.7), since: 0, peak: 0.0, tap: [vec![[0.0; 2]; 1024], vec![[0.0; 2]; 1024]] }
    }
    fn command(&mut self, c: Cmd) {
        let sr = self.sr;
        match c {
            Cmd::Next(d, n) => { let c = &mut self.ch[d]; if let Some((pcm, bpm, first, b)) = n { /* Si es la misma, sigue sonando: solo cambia dónde entra. */ if !c.nx.p.pcm.as_ref().is_some_and(|p| Arc::ptr_eq(p, &pcm)) { if let Some(old) = c.nx.p.load(Some(pcm)) { let _ = self.sh.trash.push(old); } c.nx.on = false; } else { let _ = self.sh.trash.push(pcm); } (c.nx.bpm, c.nx.first, c.nx.b, c.nx.armed) = (bpm, first, b, true); } else if let Some(old) = c.alone() { let _ = self.sh.trash.push(old); } }
            Cmd::Load(d, pcm, bpm, first) => { let c = &mut self.ch[d]; if let Some(old) = c.alone() { let _ = self.sh.trash.push(old); } if let Some(old) = c.p.load(Some(pcm)) { let _ = self.sh.trash.push(old); } c.bpm = bpm; c.first = first; c.slip = None; c.hold = 0.0; c.push = 0.0; c.off = 0.0; c.auto = false; c.sent = 1.0; c.p.seek(first); self.loose(); }
            Cmd::Grid(d, bpm, first) => { self.ch[d].bpm = bpm; self.ch[d].first = first; self.loose(); }
            Cmd::Play(d, on) => { let p = &mut self.ch[d].p; if p.pcm.is_some() { if on && p.pos >= p.len() - 1.0 { p.seek(0.0); } p.playing = on; } self.loose(); }
            Cmd::Seek(d, p) => { self.ch[d].slip = None; self.ch[d].p.seek(p); self.ch[d].past(); self.loose(); }
            Cmd::Shift(d, x) => { self.ch[d].p.shift(x); self.ch[d].past(); self.loose(); }
            Cmd::Scratch(d, on) => self.ch[d].p.scratch(on),
            Cmd::Drag(d, x) => self.ch[d].p.drag(x),
            Cmd::Loop(d, l) => self.ch[d].p.lp = l.filter(|(s, e)| e - s > 16.0),
            Cmd::Pitch(d, v) => self.ch[d].pitch = v,
            Cmd::Match(d) => { let c = &mut self.ch[d]; (c.off, c.sync, c.auto) = (0.0, true, true); }
            Cmd::Sync(d, true) if self.ch[d].sync => {}
            Cmd::Sync(d, on) => { let both = self.ch.iter().all(|c| c.p.playing); let c = &mut self.ch[d]; (c.off, c.auto, c.snap, c.free) = (0.0, false, on && both, !both); self.ch[d].sync = on; if !on { self.ch[d].synced = None; } }
            Cmd::KeyLock(d, on) => self.ch[d].p.keylock = on,
            // Como mucho 12 ms pendientes: al soltar el plato, la canción deja de moverse casi al momento.
            Cmd::Nudge(d, x) => { let c = &mut self.ch[d]; let most = 0.012 * sr; if x * c.push < 0.0 { c.push = 0.0; } c.push = (c.push + x).clamp(-most, most); }
            Cmd::Slide(d, x) => { let c = &mut self.ch[d]; let most = 0.15 * sr; c.push = (c.push + x).clamp(-most, most); }
            Cmd::Hold(d, v) => self.ch[d].hold = v,
            Cmd::Trim(d, v) => self.ch[d].trim.to = (v * 2.0).powf(1.7),
            Cmd::Eq(d, b, v) => self.ch[d].eq[b].to = if v < 0.5 { -40.0 * (1.0 - 2.0 * v).powf(1.6) } else { 9.0 * (2.0 * v - 1.0) },
            Cmd::Filter(d, v) => { let k = if (v - 0.5).abs() < 0.02 { 0.0 } else { v - 0.5 }; let c = &mut self.ch[d]; c.lp.to = if k < 0.0 { 20000.0 * (90f32 / 20000.0).powf(-2.0 * k) } else { 20000.0 }.ln(); c.hp.to = if k > 0.0 { 20.0 * 350f32.powf(2.0 * k) } else { 10.0 }.ln(); }
            Cmd::Vol(d, v) => self.ch[d].vol.to = v.powf(1.6),
            Cmd::Pfl(d, on) => self.ch[d].pfl.to = on as u8 as f32,
            Cmd::Fx(d, f) => self.ch[d].fx.set = f,
            Cmd::Cross(x) => { self.cross = x; self.fade(); }
            Cmd::Cut(on) => { self.cut = on; self.fade(); }
            Cmd::MuteBack(d, on) => self.ch[d].mute = on,
            Cmd::FxSlot(d, i, f) => match i { 0 => self.ch[d].fx.set = f, _ => self.ch[d].more[(i - 1).min(1)].set = f },
            Cmd::Roll(d, Some((s, e))) if e - s > 16.0 => { let c = &mut self.ch[d]; c.slip = c.slip.or(Some(c.p.pos)); c.p.lp = Some((s, e)); }
            Cmd::Roll(d, _) => { let c = &mut self.ch[d]; c.p.lp = None; if let Some(p) = c.slip.take() { c.p.seek(p); } }
            Cmd::MasterFx(f) => self.mfx.set = f,
            Cmd::Double(d) => { let (a, b) = self.ch.split_at_mut(1); let (from, to) = if d == 0 { (&a[0], &mut b[0]) } else { (&b[0], &mut a[0]) }; if let Some(old) = to.alone() { let _ = self.sh.trash.push(old); } if let Some(old) = to.twin(from) { let _ = self.sh.trash.push(old); } }
            Cmd::Sandbox(on) => if on != self.sandbox { self.sandbox = on; std::mem::swap(&mut self.ch, &mut self.live); self.voices.retain(|v| !v.trial); for d in 0..2 { if let Some(old) = if on { self.ch[d].same(&self.live[d]) } else { self.live[d].p.load(None) } { let _ = self.sh.trash.push(old); } } (self.t_master, self.t_pad, self.solo.v, self.solo.to) = (self.master, self.pad_vol, 0.0, 0.0); }
            Cmd::Master(v) => if self.sandbox { &mut self.t_master } else { &mut self.master }.to = v.powf(1.6) * 1.3,
            Cmd::CueMix(v) => { let (s, c) = (v * std::f32::consts::FRAC_PI_2).sin_cos(); self.cue_a.to = c; self.cue_b.to = s; }
            Cmd::CueVol(v) => self.cue_vol.to = v * 1.4,
            Cmd::PadVol(v) => if self.sandbox { &mut self.t_pad } else { &mut self.pad_vol }.to = v.powf(1.6) * 1.5,
            Cmd::Pad(i) => { if self.voices.len() == 32 { self.voices.remove(0); } self.voices.push(Voice { pad: i, at: 0, trial: self.sandbox }); }
            Cmd::PadSet(i, p) => if i < self.own.len() { self.voices.retain(|v| v.pad != i); if let Some(old) = std::mem::replace(&mut self.own[i], p) { let _ = self.sh.trash.push(old); } }
            Cmd::Demo(p) => { if let Some((old, _)) = std::mem::replace(&mut self.demo, p.map(|p| (p, 0))) { let _ = self.sh.trash.push(old); } self.sh.demo.store(self.demo.is_some(), Relaxed); }
            Cmd::StopPads => { let t = self.sandbox; self.voices.retain(|v| v.trial != t); }
        }
    }
    /// Algo se movió a mano: con Sync, el desfase que quede es el que vale.
    fn loose(&mut self) { for c in &mut self.ch { (c.free, c.snap) = (true, false); } }
    fn fade(&mut self) { let x = self.cross; let h = std::f32::consts::PI; let v = if self.cut { [((1.0 - x) / 0.06).min(1.0), (x / 0.06).min(1.0)] } else { [((x - 0.5).max(0.0) * h).cos(), ((0.5 - x).max(0.0) * h).cos()] }; for d in 0..2 { self.ch[d].xf.to = v[d]; } }
    /// Iguala el tempo con el otro plato y corrige la fase con ajustes mínimos de velocidad.
    fn follow(ch: &mut [Channel; 2], sr: f64, d: usize) {
        let o = &ch[1 - d]; let (ob, op, opl, oscr, obpm) = (o.beat_pos(sr), o.p.playing, o.p.pcm.is_some(), o.p.scr, o.bpm * o.rate());
        let c = &mut ch[d]; let mut r = None;
        if c.sync && c.p.pcm.is_some() && opl {
            let (mut k, mut q) = (1.0, obpm / c.bpm); while q > 1.42 { q /= 2.0; k *= 2.0; } while q < 0.71 { q *= 2.0; k /= 2.0; } c.synced = Some(q);
            if c.p.playing && op && !c.p.scr && !oscr && c.hold == 0.0 && (c.p.v - c.sent).abs() < 0.01 {
                let mut e = ob / k + c.off - c.beat_pos(sr); e -= e.round(); let far = e.abs() > 0.06; if !c.auto && (c.free || far && !c.snap) { c.off -= e; c.free = false; } else if far { let b = c.beat(sr); c.p.shift(e * b); } else if e.abs() > 0.006 { q *= 1.0 + (e * 0.5).clamp(-0.02, 0.02); } c.snap = false;
            } else if !c.snap { c.free = true; } r = Some(q);
        } else { c.synced = None; }
        let base = r.unwrap_or(c.rate()); let mut nudge = 0.0; if c.push != 0.0 { if c.p.playing && !c.p.scr { nudge = (c.push / (0.06 * sr)).clamp(-NUDGE, NUDGE); let went = nudge * base * EVERY as f64; c.push -= went; if c.push.abs() < 1.0 { c.push = 0.0; } if c.synced.is_some() { c.off += went / c.beat(sr); } } else { c.push = 0.0; } }
        let v = base * (1.0 + c.hold + nudge); c.sent = v; c.p.rate = v;
    }
    fn render(ch: &mut [Channel; 2], sr: f64, o: &mut [S], q: &mut [S], mut tap: Option<(&mut [Vec<S>; 2], usize)>) {
        let n = o.len(); for (d, c) in ch.iter_mut().enumerate() {
            c.blend(); c.tune(sr as f32, n); let ph = c.beat_pos(sr); let secs = (60.0 / (c.bpm * c.rate()).max(1.0)) as f32; c.fx.tick(secs, ph); for f in &mut c.more { f.tick(secs, ph); } c.back.to = if c.mute && c.p.v < -0.02 { 0.0 } else { 1.0 }; let pcm = c.p.pcm.clone(); // un Arc: no copia el audio
            let two = if c.nx.on { c.nx.p.pcm.clone() } else { None };
            for i in 0..n {
                let mut x = pcm.as_ref().map_or([0.0; 2], |p| c.p.next(p)); if let Some(q) = &two { let (y, a, b) = (c.nx.p.next(q), c.nx.out.next(), c.nx.into.next()); x = [x[0] * a + y[0] * b, x[1] * a + y[1] * b]; } else if c.nx.out.v != 1.0 { let a = c.nx.out.next(); x = [x[0] * a, x[1] * a]; if a > 0.9999 { c.nx.out.v = 1.0; } } let g = c.trim.next() * c.back.next(); x = [x[0] * g, x[1] * g];
                for b in &mut c.eqf { x = b.run(x); } x = c.hpf.run(c.lpf.run(x)); x = c.fx.run(x); for f in &mut c.more { x = f.run(x); }
                c.peak = c.peak.max(x[0].abs()).max(x[1].abs()); if let Some((t, at)) = &mut tap && let Some(y) = t[d].get_mut(*at + i) { *y = x; } let (v, p) = (c.vol.next() * c.xf.next(), c.pfl.next());
                for k in 0..2 { o[i][k] += x[k] * v; q[i][k] += x[k] * p; }
            }
            if let Some(s) = &mut c.slip { *s += c.p.v * n as f64; }
        }
    }
    /// Rellena master y cascos, que deben medir lo mismo.
    pub fn process(&mut self, out: &mut [S], cue: &mut [S]) {
        let t0 = Instant::now(); let total = out.len(); while let Some(c) = self.sh.cmds.pop() { self.command(c); }
        let rec = self.sh.recording.load(Relaxed);
        for (k, (o, q)) in out.chunks_mut(STEP).zip(cue.chunks_mut(STEP)).enumerate() {
            let n = o.len(); self.since += n; if self.since >= EVERY { self.since = 0; for d in 0..2 { Self::follow(&mut self.ch, self.sr, d); if self.sandbox { Self::follow(&mut self.live, self.sr, d); } } }
            o.fill([0.0; 2]); q.fill([0.0; 2]);
            // En Sandbox el público oye `live`; el ensayo solo va a los audífonos.
            let (mut t, mut tq) = ([[0.0; 2]; STEP], [[0.0; 2]; STEP]); let test = self.sandbox;
            if test { Self::render(&mut self.live, self.sr, o, q, Some((&mut self.tap, k * STEP))); Self::render(&mut self.ch, self.sr, &mut t[..n], &mut tq[..n], None); self.solo.to = self.ch.iter().any(|c| c.pfl.to > 0.0) as u8 as f32; } else { Self::render(&mut self.ch, self.sr, o, q, Some((&mut self.tap, k * STEP))); }
            let air = if test { &self.live } else { &self.ch }; let c = &air[(!air[0].p.playing && air[1].p.playing) as usize]; let (secs, ph) = ((60.0 / (c.bpm * c.rate()).max(1.0)) as f32, c.beat_pos(self.sr)); self.mfx.tick(secs, ph);
            for i in 0..n {
                let (mut x, mut z) = ([0.0f32; 2], [0.0f32; 2]); for v in &mut self.voices { let s = match self.own.get(v.pad) { Some(Some(p)) => [p.l.get(v.at).copied().unwrap_or(0.0) * 0.8, p.r.get(v.at).copied().unwrap_or(0.0) * 0.8], _ => [self.pads.get(v.pad).and_then(|p| p.get(v.at)).copied().unwrap_or(0.0); 2] }; let to = if v.trial { &mut z } else { &mut x }; to[0] += s[0]; to[1] += s[1]; v.at += 1; } let g = self.pad_vol.next(); x = [x[0] * g, x[1] * g]; if let Some((p, at)) = &mut self.demo { x[0] += p.l.get(*at).copied().unwrap_or(0.0); x[1] += p.r.get(*at).copied().unwrap_or(0.0); *at += 1; }
                let m = self.master.next(); let w = self.mfx.run([o[i][0] + x[0], o[i][1] + x[1]]); let at = self.sh.air_at.load(Relaxed); self.sh.air[at % AIR].store(((w[0] + w[1]) * 0.5).to_bits(), Relaxed); self.sh.air_at.store(at.wrapping_add(1), std::sync::atomic::Ordering::Release); let y = self.limit.run([w[0] * m, w[1] * m]); o[i] = y; self.peak = self.peak.max(y[0].abs()).max(y[1].abs());
                let (a, b, g) = (self.cue_a.next(), self.cue_b.next(), self.cue_vol.next());
                if test { let (m, p, s) = (self.t_master.next(), self.t_pad.next(), self.solo.next()); for k in 0..2 { let y = (t[i][k] + z[k] * p) * m; q[i][k] = (((tq[i][k] * a + y * b) * s + y * (1.0 - s)) * g).clamp(-1.0, 1.0); } } else { for k in 0..2 { q[i][k] = ((q[i][k] * a + y[k] * b) * g).clamp(-1.0, 1.0); } }
                if rec && self.sh.rec.push(y).is_err() { self.sh.lost.store(true, Relaxed); }
            }
            if self.demo.as_ref().is_some_and(|(p, at)| *at >= p.l.len() || self.ch.iter().chain(&self.live).any(|c| c.p.playing)) { if let Some((old, _)) = self.demo.take() { let _ = self.sh.trash.push(old); } self.sh.demo.store(false, Relaxed); }
            let (pads, own) = (&self.pads, &self.own); self.voices.retain(|v| v.at < match own.get(v.pad) { Some(Some(p)) => p.l.len(), _ => pads.get(v.pad).map_or(0, |p| p.len()) });
        }
        let now = self.sh.epoch.elapsed().as_secs_f64(); let decay = 0.9f64.powf(total as f64 / 512.0);
        let n = if self.sandbox { 4 } else { 2 }; for (c, st) in self.ch.iter_mut().zip(&self.sh.deck).chain(self.live.iter_mut().zip(&self.sh.live)).take(n) {
            if std::mem::take(&mut c.nx.turned) { if let Some(old) = c.nx.p.load(None) { let _ = self.sh.trash.push(old); } st.turn.fetch_add(1, Relaxed); }
            st.pos.set(c.p.pos); st.at.set(now); st.v.set(c.p.v); st.rate.set(c.rate()); st.playing.store(c.p.playing, Relaxed); st.synced.store(c.synced.is_some(), Relaxed);
            let l = c.p.lp.unwrap_or((-1.0, -1.0)); st.loop_s.set(l.0); st.loop_e.set(l.1); st.level.set((c.peak as f64).max(st.level.get() * decay)); c.peak = 0.0;
        }
        self.sh.level.set((self.peak as f64).max(self.sh.level.get() * decay)); self.peak = 0.0;
        let used = t0.elapsed().as_secs_f64() / (total as f64 / self.sr); self.sh.load.set(self.sh.load.get() * 0.95 + used * 0.05);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f64 = 48000.0;
    /// Clics cada pulso sobre un tono, para medir fase y afinación.
    fn track(bpm: f64, secs: f64, hz: f64) -> Arc<Pcm> { let n = (secs * SR) as usize; let b = 60.0 / bpm * SR; let l: Vec<f32> = (0..n).map(|i| { let t = i as f64; (0.3 * (std::f64::consts::TAU * hz * t / SR).sin() + if t % b < 60.0 { 0.5 } else { 0.0 }) as f32 }).collect(); Arc::new(Pcm { r: l.clone(), l, far: None }) }
    fn run(m: &mut Mixer, secs: f64) -> (Vec<S>, Vec<S>) { let n = (secs * SR) as usize; let (mut a, mut b) = (vec![[0.0; 2]; n], vec![[0.0; 2]; n]); for (x, y) in a.chunks_mut(256).zip(b.chunks_mut(256)) { m.process(x, y); } (a, b) }
    fn rig() -> (Arc<Shared>, Mixer) { let s = Shared::new(); let m = Mixer::new(SR, s.clone()); s.send(Cmd::Cross(0.5)); (s, m) }
    fn rms(v: &[S]) -> f32 { (v.iter().map(|x| x[0] * x[0]).sum::<f32>() / v.len() as f32).sqrt() }
    fn hz(v: &[S], f: f64) -> f64 { let (mut a, mut b) = (0.0, 0.0); for (i, x) in v.iter().enumerate() { let w = std::f64::consts::TAU * f * i as f64 / SR; a += x[0] as f64 * w.cos(); b += x[0] as f64 * w.sin(); } a.hypot(b) / v.len() as f64 }

    #[test] fn play_pause_and_end() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 3.0, 440.0), 120.0, 0.0)); run(&mut m, 0.1); assert!(rms(&run(&mut m, 0.2).0) < 1e-6); s.send(Cmd::Play(0, true)); assert!(rms(&run(&mut m, 1.0).0) > 0.1); assert!((s.deck[0].pos.get() - SR).abs() < 80.0, "{}", s.deck[0].pos.get()); s.send(Cmd::Play(0, false)); run(&mut m, 0.8); assert!(rms(&run(&mut m, 0.2).0) < 1e-4); s.send(Cmd::Play(0, true)); run(&mut m, 4.0); assert!(!s.deck[0].playing.load(Relaxed)); }
    #[test] fn sync_matches_tempo_and_phase() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(122.0, 40.0, 300.0), 122.0, 0.0)); s.send(Cmd::Load(1, track(128.0, 40.0, 500.0), 128.0, 0.0)); s.send(Cmd::Play(0, true)); run(&mut m, 0.37); s.send(Cmd::Match(1)); s.send(Cmd::Play(1, true)); run(&mut m, 5.0);
        let p = |d: usize, b: f64| s.deck[d].pos.get() / (60.0 / b * SR); let mut e = p(0, 122.0) - p(1, 128.0); e -= e.round(); assert!(e.abs() < 0.01, "fase {e}"); assert!((s.deck[1].rate.get() * 128.0 - 122.0).abs() < 1e-6); }
    /// Reproducir a mano no mueve la canción, con Sync o sin él; pulsar Sync con las dos sonando la cuadra una vez.
    #[test] fn a_mano_suena_tal_cual() {
        for (ba, sync) in [(120.0, false), (120.0, true), (124.0, true)] {
            let (s, mut m) = rig(); s.send(Cmd::Load(0, track(ba, 60.0, 300.0), ba, 0.0)); s.send(Cmd::Load(1, track(120.0, 60.0, 500.0), 120.0, 0.0)); s.send(Cmd::Sync(1, sync)); s.send(Cmd::Play(0, true)); run(&mut m, 1.13); let rate = if sync { ba / 120.0 } else { 1.0 };
            let steady = |m: &mut Mixer| { let mut last = s.deck[1].pos.get(); for _ in 0..200 { run(m, 0.01); let went = (s.deck[1].pos.get() - last) / (0.01 * SR); last = s.deck[1].pos.get(); assert!((went - rate).abs() < 0.03, "se movió: {went}, iba a {rate}"); } };
            s.send(Cmd::Play(1, true)); run(&mut m, 0.2); steady(&mut m); s.send(Cmd::Seek(1, 300_011.0)); run(&mut m, 0.01); assert!((s.deck[1].pos.get() - 300_011.0 - 0.01 * SR * rate).abs() < 40.0); steady(&mut m); s.send(Cmd::Seek(0, 100_003.0)); s.send(Cmd::Grid(0, ba, 7000.0)); run(&mut m, 0.05); steady(&mut m);
        }
        let (s, mut m) = rig(); for d in 0..2 { s.send(Cmd::Load(d, track(120.0, 60.0, 300.0), 120.0, 0.0)); s.send(Cmd::Play(d, true)); run(&mut m, 0.66); } let gap = || { let e = (s.deck[1].pos.get() - s.deck[0].pos.get()) / 24000.0; (e - e.round()).abs() }; assert!(gap() > 0.2); s.send(Cmd::Sync(1, true)); run(&mut m, 3.0); assert!(gap() < 0.01, "{}", gap());
    }
    #[test] fn keylock_keeps_pitch() { for (lock, f) in [(true, 1000.0), (false, 1100.0)] { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 20.0, 1000.0), 120.0, 0.0)); s.send(Cmd::KeyLock(0, lock)); s.send(Cmd::Pitch(0, 0.1)); s.send(Cmd::Play(0, true)); run(&mut m, 0.5); let a = run(&mut m, 2.0).0; let (x, y) = (hz(&a, f), hz(&a, if lock { 1100.0 } else { 1000.0 })); assert!(x > y * 5.0, "bloqueo {lock}: {x} {y}"); } }
    #[test] fn loop_stays_inside() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 20.0, 400.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); s.send(Cmd::Loop(0, Some((24000.0, 72000.0)))); for _ in 0..40 { run(&mut m, 0.1); assert!(s.deck[0].pos.get() < 72001.0); } assert!(s.deck[0].pos.get() >= 24000.0); }
    /// El plato mueve la canción un poquito, sin pararla ni saltar, y Sync no lo deshace.
    #[test] fn nudge_is_gentle() {
        let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 30.0, 400.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); run(&mut m, 1.0); let at = |s: &Shared| s.deck[0].pos.get(); let sr = m.sr; let a = at(&s); run(&mut m, 1.0); let plain = at(&s) - a;
        let b = at(&s); let mut last = b; for _ in 0..100 { s.send(Cmd::Nudge(0, 0.0011 * sr)); run(&mut m, 0.01); let k = (at(&s) - last) / (0.01 * sr); last = at(&s); assert!((0.9..1.12).contains(&k), "{k}"); } let more = (at(&s) - b - plain) / sr; assert!((0.02..0.045).contains(&more), "{more}");
        run(&mut m, 0.5); let c = at(&s); run(&mut m, 1.0); assert!((at(&s) - c - plain).abs() < 0.001 * sr);
        let (s, mut m) = rig(); for d in 0..2 { s.send(Cmd::Load(d, track(120.0, 40.0, 400.0), 120.0, 0.0)); s.send(Cmd::Play(d, true)); } s.send(Cmd::Sync(1, true)); run(&mut m, 1.0); for _ in 0..50 { s.send(Cmd::Nudge(1, 0.0011 * m.sr)); run(&mut m, 0.01); } run(&mut m, 3.0); let gap = (s.deck[1].pos.get() - s.deck[0].pos.get()) / m.sr; assert!((0.012..0.035).contains(&gap), "{gap}");
    }
    /// El ratón mueve justo lo que se pide, sin parar la canción y sin que la velocidad se note.
    #[test] fn el_raton_mueve_lo_justo() {
        for (sync, ms) in [(false, 20.0), (false, -20.0), (true, 15.0)] { let (s, mut m) = rig(); let sr = m.sr; for d in 0..2 { s.send(Cmd::Load(d, track(120.0, 40.0, 400.0), 120.0, 0.0)); s.send(Cmd::Play(d, true)); } s.send(Cmd::Sync(1, sync)); run(&mut m, 1.0); let gap = |s: &Shared| (s.deck[1].pos.get() - s.deck[0].pos.get()) / sr * 1000.0; let a = gap(&s); let mut last = s.deck[1].pos.get(); for i in 0..200 { if i < 20 { s.send(Cmd::Slide(1, ms / 20.0 / 1000.0 * sr)); } run(&mut m, 0.01); let k = (s.deck[1].pos.get() - last) / (0.01 * sr); last = s.deck[1].pos.get(); assert!((0.85..1.15).contains(&k), "{k}"); } let went = gap(&s) - a; assert!((went - ms).abs() < 2.0, "pedido {ms}, movido {went}"); }
    }
    #[test] fn scratch_follows_hand() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 20.0, 400.0), 120.0, 0.0)); s.send(Cmd::Seek(0, 100000.0)); s.send(Cmd::Scratch(0, true)); s.send(Cmd::Drag(0, -20000.0)); run(&mut m, 0.5); assert!((s.deck[0].pos.get() - 80000.0).abs() < 200.0, "{}", s.deck[0].pos.get()); s.send(Cmd::Scratch(0, false)); }
    #[test] fn crossfader_eq_filter_and_cue() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 60.0, 80.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); run(&mut m, 0.3); let base = rms(&run(&mut m, 1.0).0);
        s.send(Cmd::Eq(0, 0, 0.0)); run(&mut m, 0.3); let low = hz(&run(&mut m, 1.0).0, 80.0); s.send(Cmd::Eq(0, 0, 0.5)); run(&mut m, 0.3); assert!(hz(&run(&mut m, 1.0).0, 80.0) > low * 20.0);
        s.send(Cmd::Filter(0, 1.0)); run(&mut m, 0.3); let hp = hz(&run(&mut m, 1.0).0, 80.0); assert!(hp < 0.001, "{hp}"); s.send(Cmd::Filter(0, 0.5));
        s.send(Cmd::Cross(1.0)); s.send(Cmd::Pfl(0, true)); run(&mut m, 0.3); let (a, c) = run(&mut m, 1.0); assert!(rms(&a) < 1e-3 && rms(&c) > base * 0.5, "{} {}", rms(&a), rms(&c)); }
    #[test] fn effects_are_audible_and_stable() { for (k, name) in FxKind::ALL { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 60.0, 440.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); let dry = run(&mut m, 2.0).0; let (s2, mut m2) = rig(); s2.send(Cmd::Load(0, track(120.0, 60.0, 440.0), 120.0, 0.0)); s2.send(Cmd::Fx(0, FxSet { kind: k, on: true, amt: 1.0, beats: 0.5 })); s2.send(Cmd::Play(0, true)); let wet = run(&mut m2, 2.0).0;
        let d = dry.iter().zip(&wet).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / dry.len() as f32; assert!(d > 0.01, "{name}: {d}"); let long = run(&mut m2, 20.0).0; assert!(long.iter().all(|x| x[0].is_finite() && x[0].abs() <= 1.0), "{name}"); } }
    #[test] fn un_pad_acepta_otro_sonido() { let (s, mut m) = rig(); s.send(Cmd::Pad(30)); assert!(rms(&run(&mut m, 0.3).0) < 1e-6, "vacío no suena"); let own = track(120.0, 1.0, 440.0); s.send(Cmd::PadSet(30, Some(own.clone()))); s.send(Cmd::PadSet(0, Some(own.clone()))); s.send(Cmd::Pad(30)); assert!(rms(&run(&mut m, 0.5).0) > 0.02); s.send(Cmd::PadSet(30, None)); run(&mut m, 0.1); assert!(rms(&run(&mut m, 0.3).0) < 1e-4, "al quitarlo calla"); assert!(s.trash.pop().is_some(), "lo viejo no se libera en el hilo de audio"); s.send(Cmd::Pad(0)); assert!(rms(&run(&mut m, 0.5).0) > 0.02); s.send(Cmd::PadSet(0, None)); s.send(Cmd::Pad(0)); assert!(rms(&run(&mut m, 0.3).0) > 0.004, "vuelve el original"); }
    /// Lo que mueve los visuales: una canción, la otra o las dos, según lo que deje pasar el crossfader.
    #[test] fn los_visuales_oyen_la_mezcla() {
        let (s, mut m) = rig(); for (d, f) in [(0, 300.0), (1, 2000.0)] { s.send(Cmd::Load(d, track(120.0, 30.0, f), 120.0, 0.0)); s.send(Cmd::Play(d, true)); }
        for (x, a, b) in [(0.0, true, false), (0.5, true, true), (1.0, false, true)] { s.send(Cmd::Cross(x)); run(&mut m, 0.5); let mut l = vec![0.0; 4800]; s.heard(&mut l); let v: Vec<S> = l.iter().map(|x| [*x; 2]).collect(); assert_eq!((hz(&v, 300.0) > 0.05, hz(&v, 2000.0) > 0.05), (a, b), "crossfader {x}"); }
        s.send(Cmd::Master(0.0)); run(&mut m, 0.3); let mut l = vec![0.0; 2048]; s.heard(&mut l); assert!(l.iter().any(|x| x.abs() > 0.05), "el volumen general no los apaga");
    }
    #[test] fn la_muestra_de_un_efecto_no_se_cuela() {
        let (s, mut m) = rig(); let l = [(FxKind::Echo, 0.7), (FxKind::Reverb, 0.5)]; let d = Arc::new(crate::dsp::demo(&l, SR as f32)); let dry = crate::dsp::demo(&[], SR as f32); assert_eq!(d.l.len(), dry.l.len()); assert!(d.l.iter().all(|x| x.abs() <= 1.0) && d.l.iter().zip(&dry.l).any(|(a, b)| (a - b).abs() > 0.05));
        s.send(Cmd::Demo(Some(d.clone()))); assert!(rms(&run(&mut m, 1.0).0) > 0.02); assert!(s.demo.load(Relaxed)); s.send(Cmd::Demo(None)); run(&mut m, 0.2); assert!(rms(&run(&mut m, 0.2).0) < 1e-4 && !s.demo.load(Relaxed));
        s.send(Cmd::Demo(Some(d.clone()))); run(&mut m, 9.0); assert!(!s.demo.load(Relaxed), "acaba sola"); s.send(Cmd::Demo(Some(d))); s.send(Cmd::Load(0, track(120.0, 5.0, 440.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); run(&mut m, 0.1); assert!(!s.demo.load(Relaxed), "calla si suena un plato");
    }
    #[test] fn sampler_plays_and_stops() { let (s, mut m) = rig(); for i in crate::dsp::BLOCKS.iter().flat_map(|b| b * 8..b * 8 + 8) { s.send(Cmd::Pad(i)); assert!(rms(&run(&mut m, 1.5).0) > 0.004, "pad {i}"); s.send(Cmd::StopPads); run(&mut m, 0.2); } }
    #[test] fn sandbox_never_reaches_the_master() {
        let go = |test: bool| { let (s, mut m) = rig(); for d in 0..2 { s.send(Cmd::Load(d, track(120.0, 60.0, 300.0 + 200.0 * d as f64), 120.0, 0.0)); } s.send(Cmd::Play(0, true)); run(&mut m, 1.0); if test { s.send(Cmd::Sandbox(true)); let (_, c) = run(&mut m, 0.2); assert!(rms(&c) > 0.05, "el ensayo se oye en audífonos"); for c in [Cmd::Cross(1.0), Cmd::Play(1, true), Cmd::Eq(0, 0, 0.0), Cmd::Pitch(0, 0.3), Cmd::Master(0.2), Cmd::Pad(0), Cmd::Load(0, track(90.0, 9.0, 100.0), 90.0, 0.0)] { s.send(c); } } else { run(&mut m, 0.2); } let a = run(&mut m, 2.0).0; if test { assert!(s.live[0].playing.load(Relaxed) && !s.live[1].playing.load(Relaxed) && s.deck[1].playing.load(Relaxed)); s.send(Cmd::Sandbox(false)); s.send(Cmd::Cross(0.5)); } let b = run(&mut m, 1.0).0; (a, b, s.deck[0].pos.get()) };
        let (x, y) = (go(false), go(true)); let far = |a: &[S], b: &[S]| a.iter().zip(b).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max); assert!(far(&x.0, &y.0) < 1e-6 && far(&x.1, &y.1) < 1e-6, "{} {}", far(&x.0, &y.0), far(&x.1, &y.1)); assert_eq!(x.2, y.2);
    }
    #[test] fn double_cut_mute_and_master_effect() {
        let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 60.0, 440.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); run(&mut m, 1.3); s.send(Cmd::Double(0)); run(&mut m, 1.0); assert_eq!(s.deck[0].pos.get(), s.deck[1].pos.get()); s.send(Cmd::Play(1, false));
        s.send(Cmd::Cut(true)); s.send(Cmd::Cross(0.9)); run(&mut m, 0.5); assert!(rms(&run(&mut m, 0.5).0) > 0.1); s.send(Cmd::Cross(1.0)); run(&mut m, 0.3); assert!(rms(&run(&mut m, 0.5).0) < 1e-3); s.send(Cmd::Cross(0.0)); s.send(Cmd::Seek(0, 900000.0)); run(&mut m, 0.2);
        let back = |m: &mut Mixer| { s.send(Cmd::Scratch(0, true)); s.send(Cmd::Drag(0, -40000.0)); run(m, 0.06); let v = rms(&run(m, 0.05).0); s.send(Cmd::Scratch(0, false)); run(m, 0.3); v }; assert!(back(&mut m) > 0.01); s.send(Cmd::MuteBack(0, true)); assert!(back(&mut m) < 0.005);
        let dry = rms(&run(&mut m, 1.0).0); s.send(Cmd::MasterFx(FxSet { on: true, amt: 1.0, ..Default::default() })); s.send(Cmd::Play(0, false)); let wet = rms(&run(&mut m, 1.0).0); assert!(dry > 0.1 && wet > 0.01, "{dry} {wet}");
    }
    #[test] fn roll_returns_where_the_song_would_be() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 60.0, 440.0), 120.0, 0.0)); s.send(Cmd::Play(0, true)); run(&mut m, 1.0); let p = s.deck[0].pos.get(); s.send(Cmd::Roll(0, Some((48000.0, 54000.0)))); run(&mut m, 1.5); assert!(s.deck[0].pos.get() < 54001.0); s.send(Cmd::Roll(0, None)); run(&mut m, 0.5); assert!((s.deck[0].pos.get() - p - 2.0 * SR).abs() < 50.0, "{}", s.deck[0].pos.get() - p); }
    #[test] fn three_effects_at_once() { let (s, mut m) = rig(); s.send(Cmd::Load(0, track(120.0, 60.0, 440.0), 120.0, 0.0)); for i in 1..3 { s.send(Cmd::FxSlot(0, i, FxSet { kind: FxKind::ALL[i].0, on: true, amt: 1.0, beats: 0.5 })); } s.send(Cmd::Play(0, true)); run(&mut m, 2.0); let a = run(&mut m, 5.0).0; assert!(rms(&a) > 0.05 && a.iter().all(|x| x[0].is_finite() && x[0].abs() <= 1.0)); }
    /// Dos canciones a tempos distintos en un solo plato: los golpes caen juntos, la segunda se queda con el plato y no hay chasquidos.
    #[test] fn dos_canciones_en_un_plato() {
        let (s, mut m) = rig(); let (a, b) = (track(120.0, 12.0, 440.0), track(125.0, 30.0, 660.0)); let k = 120.0 / 125.0; s.send(Cmd::Load(0, a, 120.0, 0.0)); let bl = Blend { at: 96000.0, len: 192000.0, start: 0.0, k }; s.send(Cmd::Next(0, Some((b, 125.0, 0.0, bl)))); s.send(Cmd::Play(0, true));
        let x = run(&mut m, 1.8).0; assert!(hz(&x[24000..], 660.0) < hz(&x[24000..], 440.0) * 0.05, "antes solo suena la primera"); run(&mut m, 2.2); assert!(m.ch[0].nx.on); let (p, q) = (m.ch[0].p.pos, m.ch[0].nx.p.pos); let ph = |x: f64, bpm: f64| (x / (60.0 / bpm * SR)).fract(); assert!((ph(p, 120.0) - ph(q, 125.0)).abs() < 0.004, "{} {}", ph(p, 120.0), ph(q, 125.0));
        let mid = run(&mut m, 0.25).0; assert!(hz(&mid, 440.0) > 0.02 && hz(&mid, 660.0) > 0.02, "a la mitad suenan las dos"); s.send(Cmd::Pitch(0, 0.04)); run(&mut m, 0.5); let (p, q) = (m.ch[0].p.pos, m.ch[0].nx.p.pos); assert!((bl.map(p) - q).abs() < 64.0, "siguen atadas al mover el tempo");
        assert_eq!(s.deck[0].turn.load(Relaxed), 0); run(&mut m, 2.2); assert_eq!(s.deck[0].turn.load(Relaxed), 1); assert_eq!(m.ch[0].bpm, 125.0); assert!((s.deck[0].rate.get() - 1.04 * k).abs() < 1e-6 && s.deck[0].playing.load(Relaxed)); let end = run(&mut m, 1.0).0; assert!(hz(&end, 660.0) > 0.02 && hz(&end, 440.0) < 0.01); assert!(s.trash.pop().is_some(), "la primera se libera fuera del sonido");
        run(&mut m, 10.0); assert!(s.deck[0].playing.load(Relaxed), "la segunda sigue entera");
    }
    /// Volver atrás deshace la mezcla, saltar más allá no cambia de canción, y con scratch las dos van con la mano.
    #[test] fn la_mezcla_en_un_plato_obedece_a_la_mano() {
        let (s, mut m) = rig(); let bl = Blend { at: 96000.0, len: 192000.0, start: 5000.0, k: 1.0 }; let put = |s: &Shared| s.send(Cmd::Next(0, Some((track(120.0, 30.0, 660.0), 120.0, 5000.0, bl)))); s.send(Cmd::Load(0, track(120.0, 20.0, 440.0), 120.0, 0.0)); put(&s); s.send(Cmd::Play(0, true)); run(&mut m, 3.5); assert!(m.ch[0].nx.on);
        s.send(Cmd::Scratch(0, true)); s.send(Cmd::Drag(0, -24000.0)); run(&mut m, 1.0); assert!((bl.map(m.ch[0].p.pos) - m.ch[0].nx.p.pos).abs() < 64.0); s.send(Cmd::Scratch(0, false)); run(&mut m, 0.2);
        s.send(Cmd::Seek(0, 1000.0)); run(&mut m, 0.3); assert!(!m.ch[0].nx.on); assert!(hz(&run(&mut m, 0.5).0, 660.0) < 0.005); s.send(Cmd::Seek(0, 500000.0)); run(&mut m, 0.5); assert_eq!(s.deck[0].turn.load(Relaxed), 0); assert!(hz(&run(&mut m, 0.5).0, 440.0) > 0.02);
        put(&s); s.send(Cmd::Seek(0, 100000.0)); run(&mut m, 0.5); assert!(m.ch[0].nx.on); s.send(Cmd::Next(0, None)); run(&mut m, 0.2); assert!(!m.ch[0].nx.on && m.ch[0].nx.p.pcm.is_none()); assert!(hz(&run(&mut m, 0.5).0, 440.0) > 0.02);
    }
    #[test] fn fast_enough() { let (s, mut m) = rig(); for d in 0..2 { s.send(Cmd::Load(d, track(125.0, 40.0, 440.0), 125.0, 0.0)); s.send(Cmd::Pitch(d, 0.05)); s.send(Cmd::Fx(d, FxSet { on: true, ..Default::default() })); s.send(Cmd::Play(d, true)); } let t = Instant::now(); run(&mut m, 20.0); let k = t.elapsed().as_secs_f64() / 20.0; println!("CPU de audio con dos platos, bloqueo de tono y eco: {:.1} % de un núcleo", k * 100.0); if !cfg!(debug_assertions) { assert!(k < 0.1); } }
}
