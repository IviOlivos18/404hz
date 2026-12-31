//! Mandos con nombre (los usan controladores y Automix), Automix y mezcla automática.
use super::*;
use crate::midi::Ev;
#[derive(Default)]
pub struct Auto { pub on: bool, pub queue: bool, manual: bool, /// Pasar ya a la siguiente de la cola, sin esperar al final.
    skip: bool, fade: Option<Fade>, pending: Option<(usize, PathBuf, Option<usize>)> }
impl Auto { pub fn hurry(&self) -> bool { self.skip } pub fn done(&mut self) { self.skip = false; self.manual = false; } }
struct Fade { from: usize, to: usize, start: f32, end: f32, t: Instant, len: f64, auto: bool }
pub const STEPS: [(&str, &str); 21] = [("play", "pulsa Reproducir"), ("cue", "pulsa Cue"), ("sync", "pulsa Sync"), ("jog", "apoya la mano en el jog, gíralo una vuelta completa hacia delante y pulsa Listo"), ("pitch", "mueve el fader de tempo de punta a punta"), ("vol", "mueve el fader de volumen"), ("gain", "gira la ganancia (Gain o Trim)"), ("high", "gira los agudos"), ("mid", "gira los medios"), ("low", "gira los graves"), ("filter", "gira el filtro"), ("pfl", "pulsa la preescucha de auriculares"), ("load", "pulsa Cargar"), ("loop4", "pulsa Loop"), ("fx", "pulsa el botón de efecto"), ("hc1", "pulsa el pad 1"), ("hc2", "pulsa el pad 2"), ("hc3", "pulsa el pad 3"), ("hc4", "pulsa el pad 4"), ("hc5", "pulsa el pad 5"), ("hc6", "pulsa el pad 6")];
/// Lo que no todos los aparatos tienen: va al final del asistente.
pub const EXTRA: [(&str, &str); 9] = [("in", "pulsa Loop In"), ("out", "pulsa Loop Out"), ("half", "pulsa el botón que reduce el loop a la mitad"), ("double", "pulsa el botón que dobla el loop"), ("reloop", "pulsa Reloop o Exit"), ("jump-4", "pulsa el botón para saltar 4 pulsos atrás"), ("jump+4", "pulsa el botón para saltar 4 pulsos adelante"), ("fxamt", "gira la cantidad de efecto"), ("page", "pulsa un botón para cambiar la página de los pads")];
/// Pasos del asistente: (control, instrucción).
pub fn steps() -> Vec<(String, String)> { let mut v: Vec<(String, String)> = [("xfader", "Mueve el crossfader de lado a lado"), ("cuevol", "Gira el volumen de audífonos (si no pasa nada, pulsa No lo tiene)"), ("cuemix", "Gira la mezcla de audífonos Cue/Master"), ("browse", "Gira el mando de la biblioteca")].map(|(a, b)| (a.into(), b.into())).into(); for d in ["A", "B"] { for (k, t) in STEPS { v.push((format!("{d}.{k}"), format!("Plato {d}: {t}"))); } for i in 7..9 { v.push((format!("{d}.hc{i}"), format!("Plato {d}: pulsa el pad {i}"))); } } for d in ["A", "B"] { for (k, t) in EXTRA { v.push((format!("{d}.{k}"), format!("Plato {d}: {t}"))); } } v }
fn split(id: &str) -> Option<(usize, &str)> { let (d, k) = id.split_once('.')?; Some((match d { "A" => 0, "B" => 1, _ => return None }, k)) }
/// Pulsos de «loop0.5» o «roll4».
fn size(k: &str, pre: &str) -> Option<f64> { k.strip_prefix(pre).and_then(|b| b.parse::<f64>().ok()).filter(|b| (0.03..=64.0).contains(b)) }

impl App {
    pub fn ctl(&self, id: &str) -> Option<f32> { Some(match id { "xfader" => self.xf, "master" => self.master, "cuemix" => self.cuemix, "cuevol" => self.cuevol, "sampvol" => self.padvol, _ => { let (d, k) = split(id)?; let x = &self.decks[d]; match k { "vol" => x.vol, "gain" => x.trim, "low" => x.eq[0], "mid" => x.eq[1], "high" => x.eq[2], "filter" => x.filter, "pitch" => x.pitch, "fxamt" => x.fx.amt, _ => return None } } }) }
    pub fn set_ctl(&mut self, id: &str, v: f32) {
        let v = v.clamp(0.0, 1.0); match id { "xfader" => { self.xf = v; self.send(Cmd::Cross(v)); } "master" => { self.master = v; self.send(Cmd::Master(v)); } "cuemix" => { self.cuemix = v; self.send(Cmd::CueMix(v)); } "cuevol" => { self.cuevol = v; self.send(Cmd::CueVol(v)); } "sampvol" => { self.padvol = v; self.send(Cmd::PadVol(v)); }
            _ => { let Some((d, k)) = split(id) else { return }; let x = &mut self.decks[d]; let c = match k { "vol" => { x.vol = v; Cmd::Vol(d, v) } "gain" => { x.trim = v; Cmd::Trim(d, v) } "low" => { x.eq[0] = v; Cmd::Eq(d, 0, v) } "mid" => { x.eq[1] = v; Cmd::Eq(d, 1, v) } "high" => { x.eq[2] = v; Cmd::Eq(d, 2, v) } "filter" => { x.filter = v; Cmd::Filter(d, v) } "fxamt" => { x.fx.amt = v; Cmd::Fx(d, x.fx) } "pitch" => { self.set_pitch(d, v); return; } _ => return }; self.send(c); } }
    }
    pub fn press(&mut self, id: &str, down: bool) {
        if let Some(i) = id.strip_prefix("pad").and_then(|i| i.parse::<usize>().ok()) { if down && (1..9).contains(&i) { self.pad(i - 1); } return; } if let "bank-" | "bank+" = id { if down { self.banks(if id == "bank+" { 1 } else { -1 }); } return; }
        let Some((d, k)) = split(id) else { return }; if k == "cue" { if down { self.cue_down(d) } else { self.cue_up(d) } return; }
        // Los que duran mientras se mantienen: el pad del plato según su página, y el loop roll.
        if let Some(i) = k.strip_prefix("pad").and_then(|i| i.parse::<usize>().ok()) { if (1..9).contains(&i) { self.pad_press(d, i - 1, down); } return; }
        if let Some(b) = size(k, "roll") { if !down { self.decks[d].lp = None; self.send(Cmd::Roll(d, None)); } else if self.decks[d].track.is_some() { self.roll(d, b); } return; } if !down { return; }
        match k { "play" => self.play(d), "sync" => self.sync(d), "pfl" => { let p = !self.decks[d].pfl; self.decks[d].pfl = p; self.send(Cmd::Pfl(d, p)); } "keylock" => { let l = !self.decks[d].keylock; self.decks[d].keylock = l; self.send(Cmd::KeyLock(d, l)); } "tempo0" => if self.x.glide[d].take().is_none() { self.ease(d); }, "fx" => { self.decks[d].fx.on ^= true; self.set_fx(d); } "load" => self.load_sel(d),
            "in" => self.loop_in(d), "out" => self.loop_out(d), "half" => self.loop_key(d, 0.5), "double" => self.loop_key(d, 2.0), "reloop" => self.reloop(d), "fx2" | "fx3" => { let i = (k == "fx3") as usize + 1; let mut f = self.slot(d, i); f.on ^= true; self.set_slot(d, i, f); }
            "page" | "page-" => { let l = super::tools::PAGES; self.x.page[d] = (self.x.page[d] + if k == "page" { 1 } else { l.len() - 1 }) % l.len(); self.status = format!("Pads del plato {}: {}", ["A", "B"][d], l[self.x.page[d]].to_lowercase()); }
            _ => if let Some(b) = size(k, "loop") { self.set_loop(d, b); } else if let Some(b) = k.strip_prefix("jump").and_then(|b| b.parse::<f64>().ok()).filter(|b| b.abs() <= 64.0) { self.jump(d, b); } else if let Some(i) = k.strip_prefix("hc").and_then(|i| i.parse::<usize>().ok()).filter(|i| (1..9).contains(i)) { self.hotcue(d, i - 1); } }
    }
    pub fn lit(&self, id: &str) -> bool { let Some((d, k)) = split(id) else { return false }; let x = &self.decks[d]; match k { "play" => self.playing(d), "sync" => x.sync, "pfl" => x.pfl, "keylock" => x.keylock, "tempo0" => self.x.glide[d].is_some(), "fx" => x.fx.on, "fx2" | "fx3" => self.slot(d, (k == "fx3") as usize + 1).on, "out" | "reloop" => self.sh.deck[d].loop_s.get() >= 0.0, _ if size(k, "loop").is_some() => self.sh.deck[d].loop_s.get() >= 0.0 && x.lp == size(k, "loop"), _ if k.starts_with("pad") => k[3..].parse::<usize>().is_ok_and(|i| (1..9).contains(&i) && self.pad_face(d, i - 1).1.is_some()), "cue" => x.held_cue, _ => k.strip_prefix("hc").and_then(|i| i.parse::<usize>().ok()).is_some_and(|i| x.track.as_ref().is_some_and(|t| t.cues.get(i.wrapping_sub(1)).copied().flatten().is_some())) } }
    fn hand(&mut self, d: usize, on: bool) { if self.decks[d].scratching != on { self.decks[d].scratching = on; self.send(Cmd::Scratch(d, on)); } }
    pub fn jog_touch(&mut self, d: usize, on: bool) { if self.decks[d].track.is_some() { self.x.jog_end[d] = None; self.x.touched[d] = on; self.hand(d, on); } }
    /// turn = fracción de vuelta. Tocando: scratch. Sin tocar: empuja si suena, busca si está en pausa.
    pub fn jog_turn(&mut self, d: usize, turn: f64, edge: bool) { if self.decks[d].track.is_none() { return; } if self.x.touched[d] && !edge { self.send(Cmd::Drag(d, turn * 1.8 * self.sr)); } else if self.playing(d) { self.push_song(d, turn); } else if !self.x.touched[d] { self.hand(d, true); self.send(Cmd::Drag(d, turn * 1.8 * self.sr)); self.x.jog_end[d] = Some(Instant::now() + Duration::from_millis(150)); } }
    /// Con la canción sonando y sin scratch, una vuelta entera la mueve 0,14 s: para cuadrar el ritmo sin que se note.
    fn push_song(&mut self, d: usize, turn: f64) { self.send(Cmd::Nudge(d, turn * 0.14 * self.sr)); }
    pub fn midi_tick(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.x.midi.take() else { return }; let ev = m.tick(&|i| if i == "!live" { Some((self.playing(0) || self.playing(1)) as u8 as f32) } else { self.ctl(i) }, &|i| self.lit(i), self.sh.epoch.elapsed().as_millis());
        for d in 0..2 { if self.x.jog_end[d].is_some_and(|t| t < Instant::now()) { self.x.jog_end[d] = None; self.hand(d, false); } }
        for e in ev { match e {
            Ev::Set(i, v) => self.set_ctl(&i, v), // Un comando propio: al soltar se deshace lo que dura mientras se mantiene.
            Ev::Down(i) if i.starts_with('=') => { if let Some(u) = self.x.pressed.remove(&i) { self.script_undo(u); } let u = self.script(&i[1..], ctx); self.x.pressed.insert(i, u); } Ev::Up(i) if i.starts_with('=') => if let Some(u) = self.x.pressed.remove(&i) { self.script_undo(u); },
            Ev::Down(i) => self.press(&i, true), Ev::Up(i) => self.press(&i, false), Ev::Browse(k) => self.step(k as isize), Ev::Load(d) => self.load_sel(d), Ev::Status(s) => self.status = s, Ev::New(n) => { if !self.settings && !self.playing(0) && !self.playing(1) { self.settings = true; self.x.tab = 1; self.x.dev = m.names().iter().position(|x| *x == n).unwrap_or(0); } } Ev::Saved => { self.store.midi = m.saved.clone(); self.touch(); }
            Ev::Learned(_) => { self.store.midi = m.saved.clone(); if let Some(w) = self.x.wiz { self.x.wiz = Some(w + 1); } }
            Ev::Touch(d, on) => self.jog_touch(d, on), Ev::Here(n) => self.card_here(n), Ev::Gone(n) => { for (_, u) in std::mem::take(&mut self.x.pressed) { self.script_undo(u); } self.card_gone(&n); }
            Ev::Jog(d, turn, edge) => self.jog_turn(d, turn, edge),
            // Sonando y sin Vinyl solo empuja, también con el volumen abajo: así se cuadra por los audífonos antes de entrar.
            Ev::Vinyl(d, turn, vinyl) => { let on = self.playing(d); if on && !vinyl { self.push_song(d, turn); } else if self.decks[d].track.is_some() { self.hand(d, true); self.send(Cmd::Drag(d, turn * 1.8 * self.sr * if on { 2.0 } else { 1.0 })); self.x.jog_end[d] = Some(Instant::now() + Duration::from_millis(60)); } }
            Ev::Act(d, what, v) => self.act(d, &what, v), Ev::Starts => if self.store.start_reset && !self.playing(0) && !self.playing(1) { for n in ["A", "B"] { self.set_ctl(&format!("{n}.vol"), 0.0); self.set_ctl(&format!("{n}.filter"), 0.5); for k in ["pfl", "fx"] { let i = format!("{n}.{k}"); if self.lit(&i) { self.press(&i, true); } } } self.set_ctl("cuemix", 0.0); self.set_ctl("cuevol", 0.6); }
        } } self.x.midi = Some(m);
    }
    /// Acciones con estado del CMD Studio 2A. v: pulsado (botón) o ±1 (mando giratorio).
    fn act(&mut self, d: usize, what: &str, v: i32) {
        let n = ["A", "B"][d]; let loaded = self.decks[d].track.is_some(); match what {
            "tab" => self.x.side = (self.x.side + 1) % 6, "fx-knob" => { let i = format!("{n}.{}", if self.decks[d].fx.on { "fxamt" } else { "filter" }); let c = self.ctl(&i).unwrap_or(0.5); self.set_ctl(&i, c + v as f32 * 0.02); }
            "tempo-knob" => { let k = 0.00025 / self.decks[d].range as f32; let p = self.pitch_now(d) + v as f32 * k; self.set_pitch(d, p); }
            "bendUp" | "bendDown" => { let k = if what == "bendUp" { 1.0 } else { -1.0 }; if v == 0 { self.send(Cmd::Hold(d, 0.0)); } else if self.playing(d) { self.send(Cmd::Hold(d, 0.04 * k)); } else if loaded { let p = self.pos(d) + k * self.decks[d].n * 0.001; self.send(Cmd::Seek(d, p)); } }
            _ if v == 0 => {} "fx-b1" | "fx-b2" => { let l = FxKind::ALL; let i = l.iter().position(|k| k.0 == self.decks[d].fx.kind).unwrap_or(0); self.decks[d].fx.on = false; self.decks[d].fx.kind = l[(i + if what == "fx-b1" { l.len() - 1 } else { 1 }) % l.len()].0; self.set_fx(d); self.status = format!("Plato {n}: {}", self.decks[d].fx.kind.name()); }
            "fx-b3" => { self.decks[d].fx.on ^= true; self.set_fx(d); } "fx-b4" => { self.decks[d].fx.on = false; self.set_fx(d); self.set_ctl(&format!("{n}.filter"), 0.5); }
            _ if !loaded => {} "sync" => self.sync(d), "loop-b1" | "loop-b2" => if self.sh.deck[d].loop_s.get() >= 0.0 { let b = self.decks[d].lp.unwrap_or(4.0) * if what == "loop-b1" { 0.5 } else { 2.0 }; self.set_loop(d, b.clamp(0.125, 64.0)); }, "loop-b3" => self.set_loop(d, 4.0),
            "loop-b4" => self.reloop(d), _ => {}
        }
    }
    /// Vuelve al último loop, o sale del que hay.
    pub fn reloop(&mut self, d: usize) { if let Some((a, b)) = self.decks[d].last_loop { if self.sh.deck[d].loop_s.get() < 0.0 { self.decks[d].lp = Some(((b - a) / self.beat(d) * 8.0).round() / 8.0); self.send(Cmd::Loop(d, Some((a, b)))); self.send(Cmd::Seek(d, a)); } else { self.decks[d].lp = None; self.send(Cmd::Loop(d, None)); } } }
    /// Posición del fader de tempo que corresponde a lo que suena, también con sync.
    pub fn pitch_now(&self, d: usize) -> f32 { if self.decks[d].sync { ((self.sh.deck[d].rate.get() - 1.0) / self.decks[d].range * 0.5 + 0.5) as f32 } else { self.decks[d].pitch } }
    /// Vuelve poco a poco al tempo original; si alguien mueve el tempo, lo deja.
    pub fn glide(&mut self, d: usize) { let p = self.decks[d].pitch; self.x.glided[d] = p; self.x.glide[d] = Some((Instant::now(), p, 2.0)); }
    /// Lo mismo, pero tan despacio que en la mezcla no se nota: segundo y medio por cada 1 %, entre 3 y 12 segundos. Con Sync, lo suelta.
    pub fn ease(&mut self, d: usize) {
        let real = if self.decks[d].sync { self.sh.deck[d].rate.get() - 1.0 } else { (self.decks[d].pitch as f64 * 2.0 - 1.0) * self.decks[d].range }; if real.abs() > self.decks[d].range + 1e-6 { self.decks[d].range = [0.08, 0.16, 0.5].into_iter().find(|r| real.abs() <= *r).unwrap_or(0.5); }
        let p = (real / self.decks[d].range * 0.5 + 0.5) as f32; self.set_pitch(d, p); if self.decks[d].pitch == 0.5 { self.x.glide[d] = None; return; } self.glide(d); if let Some(g) = &mut self.x.glide[d] { g.2 = (real.abs() as f32 * 150.0).clamp(3.0, 12.0); }
    }
    fn free(&mut self, d: usize) { if self.decks[d].sync { let p = self.pitch_now(d); self.set_pitch(d, p); } }

    // ---- Automix ----
    pub fn known(&self, p: &Path) -> Option<Track> { self.store.tracks.get(p).cloned().or_else(|| self.files.iter().find(|t| t.path == p).cloned()) }
    pub fn enqueue(&mut self, l: Vec<Track>) { let n = l.len(); let name = l.last().map(|t| t.title.clone()).unwrap_or_default(); let mut seen: std::collections::HashSet<PathBuf> = l.iter().map(|t| t.path.clone()).collect(); self.store.queue.retain(|p| !seen.contains(p)); for t in l { if seen.remove(&t.path) { self.store.queue.push(t.path.clone()); self.store.tracks.entry(t.path.clone()).or_insert(t); } } if self.x.auto.on { self.x.auto.queue = true; } self.status = if n == 1 { format!("{name} está en la cola de Automix") } else { format!("{n} pistas en la cola de Automix") }; self.touch(); }
    pub fn mixing(&self) -> bool { self.x.auto.fade.is_some() || self.x.solo.one.as_ref().is_some_and(|o| o.live) }
    pub fn drop_fade(&mut self) { self.x.auto.fade = None; }
    pub fn automix(&mut self, on: bool) { if on && self.x.p.trial.is_some() { self.status = "Sal de Sandbox para usar Automix".into(); return; } if on { self.x.p.karaoke = false; } /* Parar a media mezcla no deja el plato atado al otro. */ if let Some(t) = self.x.auto.fade.as_ref().map(|f| f.to) { self.free(t); } let manual = on && !self.playing(0) && !self.playing(1); self.x.solo.deck = None; self.x.auto = Auto { on, queue: !self.store.queue.is_empty(), manual, ..Default::default() }; if on { self.status = "Automix en marcha".into(); } }
    /// Mezcla ahora hacia el otro plato en ocho segundos.
    pub fn mix_now(&mut self) {
        if self.x.auto.on && self.solo() && self.x.auto.fade.is_none() && (self.playing(0) || self.playing(1)) { self.status = if self.mixing() { "La siguiente ya está entrando" } else { self.x.auto.skip = true; "Pasando a la siguiente" }.into(); return; }
        let live = [self.playing(0), self.playing(1)]; let from = match live { [true, true] => (self.xf > 0.5) as usize, [true, _] => 0, [_, true] => 1, _ => { self.status = "No hay nada sonando que mezclar".into(); return; } }; let to = 1 - from; if self.x.auto.on && !live[to] && self.x.auto.fade.is_none() && !self.store.queue.is_empty() { self.x.auto.queue = true; self.x.auto.skip = true; self.status = "Pasando a la siguiente".into(); return; } if self.decks[to].track.is_none() { self.status = "Carga antes una pista en el otro plato".into(); return; }
        if !live[to] { self.follow(from, to, 0.1); self.play(to); } self.x.auto.fade = Some(Fade { from, to, start: self.xf, end: to as f32, t: Instant::now(), len: 8.0, auto: false }); self.status = format!("Mezclando hacia el plato {}", ["A", "B"][to]);
    }
    fn follow(&mut self, from: usize, to: usize, lim: f64) { let b = |a: &Self, d: usize| a.decks[d].track.as_ref().map_or(0.0, |t| t.bpm); let r = b(self, from) * self.sh.deck[from].rate.get() / b(self, to).max(1.0); if [r, r * 2.0, r / 2.0].iter().any(|v| (v - 1.0).abs() < lim) { self.free(from); if !self.decks[to].sync { self.sync(to); } self.send(Cmd::Match(to)); } }
    fn left(&self, d: usize) -> f64 { (self.decks[d].n - self.pos(d)) / self.sr / self.sh.deck[d].rate.get().max(0.1) }
    pub fn auto_tick(&mut self) {
        for d in 0..2 { if let Some((t, p, secs)) = self.x.glide[d] { let k = (t.elapsed().as_secs_f32() / secs).min(1.0); if self.decks[d].sync || (self.decks[d].pitch - self.x.glided[d]).abs() > 1e-4 { self.x.glide[d] = None; continue; } self.set_pitch(d, p + (0.5 - p) * k); self.x.glided[d] = self.decks[d].pitch; if k == 1.0 { self.x.glide[d] = None; } } }
        if let Some(f) = &self.x.auto.fade { let k = (f.t.elapsed().as_secs_f64() / f.len).min(1.0); let v = f.start + (f.end - f.start) * k as f32; let (from, to, auto) = (f.from, f.to, f.auto); self.set_ctl("xfader", v);
            if k == 1.0 { self.x.auto.fade = None; self.send(Cmd::Play(from, false)); self.sh.deck[from].playing.store(false, Relaxed); self.free(to); if auto { self.glide(to); } } return; }
        self.solo_check(); if !self.x.auto.on { return; }
        if let Some((to, path, from)) = self.x.auto.pending.clone() {
            if self.decks[to].loading { return; } self.x.auto.pending = None; self.store.queue.retain(|p| *p != path); self.touch(); if self.decks[to].track.as_ref().is_none_or(|t| t.path != path) { return; } // no se pudo abrir: sigue con la próxima
            self.x.auto.manual = false; match from.filter(|f| self.playing(*f)) { None => { self.set_ctl("xfader", to as f32); self.play(to); } Some(f) => { self.follow(f, to, 0.08); self.play(to); let len = (self.left(f) - 0.2).clamp(0.25, if std::mem::take(&mut self.x.auto.skip) { 8.0 } else { 16.0 }); self.x.auto.fade = Some(Fade { from: f, to, start: self.xf, end: to as f32, t: Instant::now(), len, auto: true }); } } return;
        }
        let live = [self.playing(0), self.playing(1)]; let from = live.iter().position(|p| *p);
        if self.solo() { /* Con los dos sonando sigue en el que estaba; en pausa, espera a que se reanude. */ let d = if live == [true, true] { self.x.solo.deck } else { from }; if let Some(d) = d { self.solo_tick(d); return; } if self.x.solo.one.as_ref().is_some_and(|o| self.decks[o.d].n - self.pos(o.d) > self.sr) { return; } }
        if live == [true, true] { return; }
        if let Some(f) = from { if !self.x.auto.skip && (self.sh.deck[f].loop_s.get() >= 0.0 || self.left(f) > (self.decks[f].n / self.sr / self.sh.deck[f].rate.get().max(0.1) / 3.0).min(20.0)) { return; } } else if !self.x.auto.queue && !self.x.auto.manual { return; }
        let to = from.map_or((self.xf > 0.5) as usize, |f| 1 - f); if self.decks[to].loading { return; }
        if from.is_none() && !self.x.auto.queue && self.decks[to].track.is_some() { self.x.auto.manual = false; self.set_ctl("xfader", to as f32); self.play(to); return; }
        let next = if self.x.auto.queue { while let Some(p) = self.store.queue.first().cloned() { if self.known(&p).is_some() { break; } self.store.queue.remove(0); } self.store.queue.iter().filter(|p| !self.gone(p)).find_map(|p| self.known(p)) } else { let v = self.visible(); let cur = from.and_then(|f| self.decks[f].track.as_ref()).map(|t| t.path.clone()).or(self.sel.clone()); let i = v.iter().position(|t| Some(&t.path) == cur.as_ref()); match i { Some(i) => v.get((i + from.is_some() as usize) % v.len()).cloned(), None => v.first().cloned() } };
        match next { Some(t) => { self.x.auto.pending = Some((to, t.path.clone(), from)); self.load(to, t); } None => if { self.x.auto.skip = false; from.is_none() } { self.automix(false); self.status = if self.store.queue.iter().any(|p| self.gone(p)) { "Automix ha terminado: lo que queda en la cola está en un disco sin conectar" } else { "Automix ha terminado" }.into(); } }
    }
    /// Encadena cada pista con la más cercana en tempo y tono.
    pub fn sort_queue(&mut self) {
        let mut l: Vec<Track> = self.store.queue.iter().filter_map(|p| self.known(p)).collect(); let mut cur = (0..2).find(|d| self.playing(*d)).and_then(|d| self.decks[d].track.clone()).or(l.first().cloned()); let mut out = vec![];
        while !l.is_empty() { let cost = |t: &Track| cur.as_ref().map_or(0.0, |c| library::tempo_gap(t.bpm, c.bpm) * 10.0 + if library::keys_match(&t.key, &c.key) { 0.0 } else { 0.4 }); let i = (0..l.len()).min_by(|a, b| cost(&l[*a]).total_cmp(&cost(&l[*b]))).unwrap(); let t = l.remove(i); out.push(t.path.clone()); cur = Some(t); } self.store.queue = out; self.touch();
    }
    pub fn shuffle_queue(&mut self) { let mut s = self.sh.epoch.elapsed().as_nanos() as u64 | 1; for i in (1..self.store.queue.len()).rev() { s ^= s << 13; s ^= s >> 7; s ^= s << 17; self.store.queue.swap(i, (s % (i as u64 + 1)) as usize); } self.touch(); }
}
