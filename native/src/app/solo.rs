//! Automix en un solo plato: la canción que sigue se prepara y entra en el mismo, cuadrada con la que suena.
use super::*;
use crate::mixer::Blend;
/// Número de plato con el que se pide abrir la que sigue.
pub const NEXT: usize = 2;
#[derive(Default)]
pub struct Solo { pub one: Option<One>, pub deck: Option<usize>, turn: [u64; 2], n: u64, pub bad: std::collections::HashSet<PathBuf>, look: Option<Instant> }
/// La que sigue: en qué plato entra, su audio y su onda, y dónde se mezclan.
pub struct One { pub d: usize, path: PathBuf, pub k: Deck, pub plan: Option<Blend>, /// Ya empezó a entrar: la cola no la cambia.
    pub live: bool, quick: bool, guess: bool, sig: Option<[f64; 5]>, ticket: u64 }

/// Lo que hace falta de cada canción para decidir la mezcla: tiempo y primer golpe en muestras, duración y parte que se oye.
#[derive(Clone, Copy)]
pub struct Song { pub bpm: f64, pub first: f64, pub n: f64, pub from: f64, pub to: f64 }
/// Entra en un compás y a tempo. Si los tempos no se parecen, cada una va al suyo. `quick`: en cuanto se pueda.
pub fn plan(a: Song, b: Song, pos: f64, rate: f64, sr: f64, quick: bool) -> Option<Blend> {
    let beat = |s: &Song| 60.0 / if s.bpm > 0.0 { s.bpm } else { 120.0 } * sr; let (ba, bb) = (beat(&a), beat(&b)); let room = a.n - 256.0; let mut k = bb / ba; while k > 1.42 { k /= 2.0; } while k < 0.71 { k *= 2.0; } let fits = a.bpm > 0.0 && b.bpm > 0.0 && (rate * k - 1.0).abs() < 0.08; if !fits { k = 1.0; }
    let start = b.first + ((b.from - b.first) / bb + 0.1).floor().max(0.0) * bb; let bar = ba * 4.0; let up = |p: f64| a.first + ((p - a.first) / bar).ceil() * bar; let soon = pos + 0.3 * sr;
    let most = ((a.n / ba).min((b.n - start) / k / ba) / 3.0 / 4.0).floor() * 4.0; let mut beats = if quick { 16.0f64 } else { 32.0 }.min(most).max(4.0);
    let mut at = if quick { up(soon) } else { a.first + ((a.to.min(room) - beats * ba - a.first) / bar).floor() * bar }; if at < soon { at = up(soon); } while beats > 4.0 && at + beats * ba > room { beats -= 4.0; } let mut len = beats * ba; let mut from = start;
    // Queda menos de un compás: entra ya, a la altura del pulso que toque.
    if at + len > room { at = soon; len = room - at; if len < 0.1 * sr { return None; } if fits { from += ((at - a.first) / ba).rem_euclid(1.0) * ba * k; } } if from + len * k > b.n { return None; } Some(Blend { at, len, start: from, k })
}

impl App {
    pub fn solo(&self) -> bool { !self.store.two_decks }
    /// Elige si Automix encadena en el mismo plato o pasa de uno a otro.
    pub fn two_decks(&mut self, on: bool) { if self.store.two_decks == on { return; } if self.mixing() { self.status = "Espera a que termine la mezcla para cambiar".into(); return; } self.solo_drop(); self.store.two_decks = on; self.status = if on { "Automix pasa de un plato al otro" } else { "Automix mezcla en un solo plato" }.into(); self.touch(); }
    pub fn solo_drop(&mut self) { if let Some(o) = self.x.solo.one.take() { self.send(Cmd::Next(o.d, None)); } }
    /// La que entraba ya es la del plato: título, onda, cues y tempo pasan a ser los suyos.
    pub fn solo_turn(&mut self) {
        for d in 0..2 {
            let n = self.sh.deck[d].turn.load(Relaxed); if n == self.x.solo.turn[d] { continue; } self.x.solo.turn[d] = n; let Some(o) = self.x.solo.one.take_if(|o| o.d == d) else { continue }; self.forget_loop(d); let rate = self.sh.deck[d].rate.get(); let k = &mut self.decks[d]; let title = o.k.track.as_ref().map(|t| t.title.clone()).unwrap_or_default();
            k.ticket += 1; (k.track, k.n, k.wave, k._pcm, k.hits, k.seen, k.cue) = (o.k.track, o.k.n, o.k.wave, o.k._pcm, o.k.hits, o.k.seen, o.k.cue); (k.overview, k.lp, k.last_loop, k.held_cue) = (None, None, None, false); if !k.sync { k.pitch = (((rate - 1.0) / k.range + 1.0) / 2.0).clamp(0.0, 1.0) as f32; }
            self.x.played.retain(|p| *p != o.path); self.x.played.insert(0, o.path.clone()); if !self.decks[d].sync { self.glide(d); } if !o.guess { self.keep(d); } self.status = format!("Suena {title}");
        }
    }
    /// Posición mientras la ventana aún no sabe que la canción cambió: así no salta por un instante.
    pub fn solo_pos(&self, d: usize, p: f64) -> f64 { if self.sh.deck[d].turn.load(Relaxed) != self.x.solo.turn[d] && let Some(b) = self.x.solo.one.as_ref().filter(|o| o.d == d).and_then(|o| o.plan) { b.at + (p - b.start) / b.k } else { p } }
    pub fn solo_loaded(&mut self, l: library::Loaded) {
        let sr = self.sr; let Some(o) = self.x.solo.one.as_mut().filter(|o| o.k.ticket == l.ticket) else { return }; let k = &mut o.k; (k.loading, k.n, k.hits, k.seen, k.cue) = (false, l.pcm.len() as f64, hits::find(&l.wave), Arc::as_ptr(&l.wave) as usize, l.track.first * sr); (k.wave, k._pcm, k.track) = (Some(l.wave), Some(l.pcm), Some(l.track)); o.guess = l.guess;
    }
    pub fn solo_failed(&mut self, n: u64, p: PathBuf, e: String) { if self.x.solo.one.as_ref().is_some_and(|o| o.k.ticket == n) { self.solo_drop(); self.status = format!("Automix salta {}: {e}", p.file_name().unwrap_or_default().to_string_lossy()); /* Con su disco quitado sigue en la cola: entra cuando vuelva. */ if p.is_file() || !crate::drives::outside(&p) { self.store.queue.retain(|q| *q != p); } self.x.solo.bad.insert(p); self.touch(); } }
    /// Más de una canción larga que se lee mientras espera su turno.
    pub fn solo_more(&mut self, f: &Arc<hz404_core::far::Far>, m: &library::More) {
        let sr = self.sr; let Some(o) = self.x.solo.one.as_mut().filter(|o| o.k._pcm.as_ref().and_then(|p| p.far.as_ref()).is_some_and(|x| Arc::ptr_eq(x, f))) else { return }; let k = &mut o.k; k.n = f.len() as f64;
        match m { library::More::Wave(w) => k.wave = Some(w.clone()), library::More::Done { wave, grid, key, dur, guess } => { k.hits = hits::find(wave); k.seen = Arc::as_ptr(wave) as usize; k.wave = Some(wave.clone()); if let Some(t) = &mut k.track { if *guess == Some((t.bpm, t.first)) { t.bpm = 0.0; } grid.put(t); t.key = key.clone(); t.dur = *dur; k.cue = t.first * sr; } o.guess = false; } }
    }
    /// Deja de preparar la que sigue si ya no hace falta. Si está entrando, termina.
    pub fn solo_check(&mut self) {
        let Some(o) = &self.x.solo.one else { return }; let d = o.d; let p = self.pos(d); let entering = o.plan.is_some_and(|b| b.holds(p) || b.closing(p, self.sr)); if o.ticket != self.decks[d].ticket || (!self.x.auto.on || !self.solo()) && !entering { self.solo_drop(); }
    }
    fn solo_next(&self, d: usize) -> Option<Track> {
        let bad = &self.x.solo.bad; if self.x.auto.queue { return self.store.queue.iter().filter(|p| !bad.contains(*p) && !self.gone(p)).find_map(|p| self.known(p)); }
        let v = self.visible(); let cur = self.decks[d].track.as_ref().map(|t| &t.path); let i = v.iter().position(|t| Some(&t.path) == cur).map_or(0, |i| i + 1); (0..v.len()).map(|j| &v[(i + j) % v.len()]).find(|t| !t.bad && !bad.contains(&t.path)).cloned()
    }
    pub fn solo_tick(&mut self, d: usize) {
        if self.x.solo.one.as_ref().is_some_and(|o| o.d != d) { self.solo_drop(); } self.x.solo.deck = Some(d); if self.decks[d].loading { return; } let (pos, sr, rate) = (self.pos(d), self.sr, self.sh.deck[d].rate.get().max(0.1));
        if let Some(o) = &mut self.x.solo.one && o.plan.is_some_and(|b| b.holds(pos)) { if !o.live { o.live = true; let (p, t) = (o.path.clone(), o.k.track.as_ref().map(|t| t.title.clone()).unwrap_or_default()); self.x.auto.done(); self.store.queue.retain(|q| *q != p); self.touch(); self.status = format!("Entra {t}"); } return; }
        if self.x.solo.one.as_ref().is_some_and(|o| o.live && o.plan.is_some_and(|b| b.closing(pos, sr))) { return; }
        // Qué sigue: la cola puede cambiar hasta que empieza a entrar.
        if self.x.solo.one.as_ref().is_none_or(|o| !o.live) && self.x.solo.look.is_none_or(|t| t.elapsed() > Duration::from_millis(400)) {
            self.x.solo.look = Some(Instant::now()); let next = self.solo_next(d); if next.as_ref().map(|t| &t.path) != self.x.solo.one.as_ref().map(|o| &o.path) {
                self.solo_drop(); if let Some(t) = next { self.x.solo.n += 1; let n = self.x.solo.n; let t = self.store.tracks.get(&t.path).cloned().unwrap_or(t); self.x.solo.one = Some(One { d, path: t.path.clone(), k: Deck { ticket: n, loading: true, ..Default::default() }, plan: None, live: false, quick: false, guess: false, sig: None, ticket: self.decks[d].ticket }); self.work.load(NEXT, n, t); }
            }
            if self.x.solo.one.is_none() && self.x.auto.hurry() { self.x.auto.done(); self.status = "No hay otra canción a la que pasar".into(); }
        }
        let quick = self.x.auto.hurry(); let Some(o) = &self.x.solo.one else { return }; if o.k.loading { return; } let song = |k: &Deck| -> Option<Song> { let (t, w) = (k.track.as_ref()?, k.wave.as_ref()?); /* De una larga puede faltar por leer: el silencio del final aún no se sabe. */ let far = k._pcm.as_ref().is_some_and(|p| p.far.is_some()); let (from, to) = if far { (t.first * sr, k.n) } else { wave::heard(w) }; Some(Song { bpm: t.bpm, first: t.first * sr, n: k.n, from, to }) };
        let (Some(ta), Some(tb)) = (&self.decks[d].track, &o.k.track) else { return }; let near = if tb.bpm > 0.0 { (ta.bpm * rate / tb.bpm * 50.0).round() } else { 0.0 }; let sig = [ta.bpm, ta.first, tb.bpm, tb.first, near]; let gone = o.plan.is_some_and(|b| pos >= b.at + b.len); if o.sig == Some(sig) && o.quick >= quick && !gone { return; }
        let (Some(a), Some(b)) = (song(&self.decks[d]), song(&o.k)) else { return }; let bl = plan(a, b, pos, rate, sr, quick); let next = o.k._pcm.clone().map(|p| (p, tb.bpm, tb.first * sr)); let o = self.x.solo.one.as_mut().unwrap(); (o.sig, o.quick, o.plan, o.live) = (Some(sig), quick, bl, o.live && bl.is_some());
        match (bl, next) { (Some(b), Some((p, bpm, first))) => self.send(Cmd::Next(d, Some((p, bpm, first, b)))), _ => self.send(Cmd::Next(d, None)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f64 = 48000.0; fn song(bpm: f64, secs: f64) -> Song { Song { bpm, first: 4800.0, n: secs * SR, from: 4800.0, to: secs * SR } }
    #[test] fn entra_en_compas_y_a_tempo() {
        let a = song(124.0, 240.0); let b = song(128.0, 200.0); let p = plan(a, b, 1e6, 1.0, SR, false).unwrap(); let beat = 60.0 / 124.0 * SR; let bars = (p.at - a.first) / beat / 4.0; assert!((bars - bars.round()).abs() < 1e-6); assert!((p.len / beat - 32.0).abs() < 1e-6 && p.at + p.len <= a.n && p.at + p.len > a.n - 5.0 * beat);
        assert!((p.k - 124.0 / 128.0).abs() < 1e-9); let phase = (p.start - b.first) / (60.0 / 128.0 * SR); assert!((phase - phase.round()).abs() < 1e-6);
        let q = plan(a, b, 1e6, 1.0, SR, true).unwrap(); assert!(q.at > 1e6 && q.at < 1e6 + 5.0 * beat && (q.len / beat - 16.0).abs() < 1e-6);
    }
    #[test] fn casos_raros() {
        let a = song(120.0, 180.0); assert_eq!(plan(a, song(90.0, 180.0), 0.0, 1.0, SR, false).unwrap().k, 1.0); assert!((plan(a, song(60.5, 180.0), 0.0, 1.0, SR, false).unwrap().k - 120.0 / 121.0).abs() < 1e-9, "a la mitad también cuadra");
        let quiet = Song { to: 150.0 * SR, ..a }; let p = plan(quiet, a, 0.0, 1.0, SR, false).unwrap(); assert!(p.at + p.len <= 150.0 * SR, "el silencio del final no cuenta");
        for left in [30.0, 6.0, 1.5, 0.6] { let pos = a.n - left * SR; let p = plan(a, a, pos, 1.0, SR, false).unwrap(); assert!(p.at >= pos && p.at + p.len <= a.n - 255.0 && p.len > 0.0, "{left} {p:?}"); let beat = SR / 2.0; let (x, y) = ((p.at - a.first) / beat, (p.start - a.first) / beat); let e = x - y; assert!((e - e.round()).abs() < 1e-6, "{left}: los golpes caen juntos"); }
        assert!(plan(a, a, a.n - 0.2 * SR, 1.0, SR, false).is_none()); let short = plan(song(120.0, 8.0), song(120.0, 5.0), 0.0, 1.0, SR, false).unwrap(); assert!(short.start + short.len <= 5.0 * SR); plan(song(0.0, 100.0), song(0.0, 100.0), 0.0, 1.0, SR, false).unwrap();
    }
}
