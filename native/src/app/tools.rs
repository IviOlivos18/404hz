//! Los cuatro bloques de cada plato: efectos, hot cues, pads y loop.
use super::*;
pub const PAGES: [&str; 6] = ["Hot cues", "Loops", "Sampler", "Saltos", "Loop roll", "Rejilla"];
const JUMPS: [(f64, &str); 8] = [(-16.0, "−16"), (-8.0, "−8"), (-4.0, "−4"), (-1.0, "−1"), (1.0, "+1"), (4.0, "+4"), (8.0, "+8"), (16.0, "+16")];
const ROLLS: [f64; 8] = [0.125, 0.25, 0.5, 0.75, 1.0, 2.0, 4.0, 8.0];
const PAD_LOOPS: [f64; 8] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 0.0, 0.0];
const GRIDS: [(&str, &str); 8] = [("−5 ms", "Atrasa la rejilla"), ("+5 ms", "Adelanta la rejilla"), ("÷2", "Mitad de BPM"), ("×2", "Doble de BPM"), ("Aquí", "Pone un pulso en este punto"), ("Tap", "Pulsa al ritmo para medir los BPM"), ("−0,1", "Baja un poco los BPM"), ("+0,1", "Sube un poco los BPM")];
pub fn beats(b: f64) -> String { match b { 0.03125 => "1/32".into(), 0.0625 => "1/16".into(), 0.125 => "1/8".into(), 0.25 => "1/4".into(), 0.5 => "1/2".into(), 0.75 => "3/4".into(), b => format!("{b}") } }
/// Pulsos escritos a mano: «3», «1/2», «0,75» o «1 1/2».
pub fn typed_beats(s: &str) -> Option<f64> { let one = |t: &str| -> Option<f64> { let n = |x: &str| x.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0); match t.split_once('/') { Some((a, b)) => Some(n(a)? / n(b).filter(|b| *b > 0.0)?), None => n(t) } }; let s = s.trim(); let b = match s.split_once(' ') { Some((a, b)) if b.contains('/') && !a.contains('/') && !b.trim_start().starts_with('/') => one(a)? + one(b)?, _ => one(s)? }; (1.0 / 32.0..=64.0).contains(&b).then_some(b) }
#[derive(Default)]
pub struct Tools { /// Lo que se está escribiendo en el tamaño del loop.
    size: [Option<String>; 2], start: [Option<f64>; 2], bank: [usize; 2], taps: Vec<Instant>, roll: [Option<usize>; 2] }

impl App {
    pub fn deck_tools(&mut self, ui: &mut Ui, d: usize, a: Rect, flip: bool) {
        let (fx, pads, col) = (!self.hidden(FX), !self.hidden(GRID), pal().col[d]); let gap = 12.0; let wide = (a.width() - gap) * 0.57; let slim = a.width() - gap - wide; let half = (a.height() - 12.0) / 2.0;
        let (lx, sx) = if flip { (a.right() - wide, a.left()) } else { (a.left(), a.right() - slim) }; let y2 = a.top() + half + 12.0; if fx { self.fx_block(ui, d, r(lx, a.top(), wide, half), col); } if pads { self.pad_block(ui, d, r(lx, y2, wide, half), col); }
        let full = |on: bool, y: f32| if on { r(sx, y, slim, half) } else { r(a.left(), y, a.width(), half) }; self.cue_block(ui, d, full(fx, a.top()), col); self.loop_block(ui, d, full(pads, y2), col); ui.painter().hline(a.x_range(), y2 - 6.0, Stroke::new(1.0, mix(pal().panel, pal().line, 0.7)));
    }
    fn title(ui: &Ui, b: Rect, s: &str) { text(ui, pos2(b.left(), b.top() + 7.0), Align2::LEFT_CENTER, s, bold(9.5), pal().dim, 90.0); }

    fn fx_block(&mut self, ui: &mut Ui, d: usize, b: Rect, col: Color32) {
        Self::title(ui, b, "EFECTOS"); let step = (b.height() - 17.0) / 3.0; let h = (step - 4.0).min(24.0);
        for i in 0..3 { let y = b.top() + 17.0 + i as f32 * step; let mut f = self.slot(d, i); let mut ch = false; let mut combo = None; let w = (b.width() * 0.46).min(110.0);
            if button_as(ui, r(b.left(), y, w, h), ("efecto", d, i), f.kind.name(), if f.on { Look { fill: col, ink: pal().well, strong: true, font: 10.5, ..flat() } } else { Look { font: 10.5, ..hollow() } }, "Clic: activar o quitar").clicked() { f.on ^= true; ch = true; }
            let m = r(b.left() + w + 2.0, y, 20.0, h); let x = button_as(ui, m, ("elegir", d, i), "", hollow(), "Elegir efecto y duración"); tri(ui, m.center(), 3.4, 1, pal().ink);
            egui::Popup::menu(&x).width(150.0).show(|ui| { for (k, s) in FxKind::ALL { if ui.selectable_label(f.kind == k, s).clicked() { if f.kind != k { f.on = false; } f.kind = k; ch = true; } } ui.separator(); ui.horizontal(|ui| for t in [0.25, 0.5, 0.75, 1.0, 2.0] { if ui.selectable_label(f.beats == t, beats(t as f64)).clicked() { f.beats = t; ch = true; } }); let l = self.sound_combos(); if !l.is_empty() { ui.separator(); ui.weak("Combinados"); for (n, s) in l { if ui.button(n).clicked() { combo = Some(s); } } } ui.separator(); if ui.button("Añadir más…").clicked() { self.settings = true; self.x.tab = 9; } });
            ch |= fader(ui, r(m.right() + 6.0, y, (b.right() - m.right() - 6.0).max(20.0), h), ("fuerza", d, i), &mut f.amt, 0.5, false); if let Some(l) = combo { self.put_combo(d, &l, false); } else if ch { self.set_slot(d, i, f); } }
    }
    pub fn slot(&self, d: usize, i: usize) -> FxSet { if i == 0 { self.decks[d].fx } else { self.decks[d].more[i - 1] } }
    pub fn set_slot(&mut self, d: usize, i: usize, f: FxSet) { if i == 0 { self.decks[d].fx = f; self.set_fx(d); } else { self.decks[d].more[i - 1] = f; self.send(Cmd::FxSlot(d, i, f)); } }

    fn cue_block(&mut self, ui: &mut Ui, d: usize, b: Rect, col: Color32) {
        Self::title(ui, b, "HOT CUES"); let more = !self.hidden(CUES2); if !more { self.x.t.bank[d] = 0; } let from = self.x.t.bank[d] * 4; if more { for (k, s) in ["1-4", "5-8"].iter().enumerate() { let on = self.x.t.bank[d] == k; let q = r(b.right() - 62.0 + k as f32 * 32.0, b.top(), 30.0, 14.0); let x = ui.interact(q, ui.scope_id().with(("banco-cue", d, k)), Sense::click()); text(ui, q.center(), Align2::CENTER_CENTER, s, bold(9.5), if on { col } else if x.hovered() { pal().ink } else { pal().dim }, 30.0); if x.clicked() { self.x.t.bank[d] = k; } } }
        let cues = self.decks[d].track.as_ref().map_or([None; 8], |t| t.cues); let step = (b.height() - 17.0) / 4.0; let h = (step - 3.0).min(22.0);
        for i in from..from + 4 { let q = r(b.left(), b.top() + 17.0 + (i - from) as f32 * step, b.width(), h); let set = cues[i]; let x = button_as(ui, q, ("hc", d, i), "", if set.is_some() { Look { fill: mix(pal().well, CUES[i], 0.3), edge: CUES[i], ..flat() } } else { hollow() }, if set.is_some() { "Saltar a este punto" } else { "Marcar este punto" }); ui.painter().rect_filled(r(q.left() + 1.0, q.top() + 1.0, 18.0, h - 2.0), 3.0, if set.is_some() { CUES[i] } else { pal().panel }); text(ui, pos2(q.left() + 10.0, q.center().y), Align2::CENTER_CENTER, &format!("{}", i + 1), bold(10.0), if set.is_some() { pal().well } else { pal().dim }, 16.0);
            if let Some(s) = set { text(ui, pos2(q.left() + 26.0, q.center().y), Align2::LEFT_CENTER, &format!("{}.{}", clock(s), (s.fract() * 10.0) as u8), mono(10.5), pal().ink, b.width() - 48.0); let z = r(q.right() - 20.0, q.top(), 20.0, h); let k = ui.interact(z, ui.scope_id().with(("quitar-cue", d, i)), Sense::click()).on_hover_text("Borrar"); text(ui, z.center(), Align2::CENTER_CENTER, "×", bold(12.0), if k.hovered() { pal().ink } else { pal().dim }, 16.0); if k.clicked() || x.secondary_clicked() { self.drop_cue(d, i); continue; } } if x.clicked() { self.hotcue(d, i); } }
    }
    fn drop_cue(&mut self, d: usize, i: usize) { if let Some(t) = &mut self.decks[d].track { t.cues[i] = None; self.keep(d); } }

    fn pad_block(&mut self, ui: &mut Ui, d: usize, b: Rect, col: Color32) {
        Self::title(ui, b, "PADS"); let p = self.x.page[d]; let n = r(b.right() - 116.0, b.top() - 2.0, 116.0, 18.0); for (k, x, by) in [("‹", n.left(), PAGES.len() - 1), ("›", n.right() - 18.0, 1)] { if button_as(ui, r(x, n.top(), 18.0, 18.0), ("pagina", d, by), k, Look { font: 12.0, ..hollow() }, "Cambiar de página").clicked() { self.x.page[d] = (p + by) % PAGES.len(); } }
        let m = r(n.left() + 20.0, n.top(), 76.0, 18.0); let x = button_as(ui, m, ("paginas", d), PAGES[p], Look { font: 10.0, strong: true, fill: Color32::TRANSPARENT, ..flat() }, "Elegir página"); egui::Popup::menu(&x).width(120.0).show(|ui| for (i, s) in PAGES.iter().enumerate() { if ui.selectable_label(p == i, *s).clicked() { self.x.page[d] = i; } });
        let (g, top) = (4.0, b.top() + 21.0); let (w, h) = ((b.width() - g * 3.0) / 4.0, ((b.bottom() - top - g) / 2.0).min(38.0));
        for i in 0..8 { let (s, on) = self.pad_face(d, i); let l = Look { font: 9.5, ..match on { Some(c) => Look { fill: c, ink: pal().well, strong: true, ..flat() }, None => Look { edge: mix(pal().line, col, 0.35), ..hollow() } } }; let q = r(b.left() + (i % 4) as f32 * (w + g), top + (i / 4) as f32 * (h + g), w, h); let x = button_as(ui, q, ("pad-plato", d, i), &s, l, if p == 5 { GRIDS[i].1 } else { "" }); if hit(ui, &x) { self.pad_press(d, i, true); } if x.secondary_clicked() && p == 0 { self.drop_cue(d, i); } }
        if ui.input(|i| i.pointer.primary_released()) && let Some(i) = self.x.t.roll[d] { self.pad_press(d, i, false); }
    }
    /// Texto y color encendido de un pad según la página.
    pub fn pad_face(&self, d: usize, i: usize) -> (String, Option<Color32>) {
        let col = pal().col[d]; let live = self.sh.deck[d].loop_s.get() >= 0.0; let lp = self.decks[d].lp; match self.x.page[d] {
            0 => { let c = self.decks[d].track.as_ref().and_then(|t| t.cues[i]); (c.map_or(format!("{}", i + 1), clock), c.map(|_| CUES[i])) } 1 => match i { 6 => ("÷2".into(), None), 7 => ("×2".into(), None), _ => (beats(PAD_LOOPS[i]), (live && lp == Some(PAD_LOOPS[i])).then_some(col)) },
            2 => (self.pad_name(i), None), 3 => (JUMPS[i].1.into(), None), 4 => (beats(ROLLS[i]), (self.x.t.roll[d] == Some(i)).then_some(pal().hot)), _ => (GRIDS[i].0.into(), None) }
    }
    /// Un pad, desde el ratón o el teclado.
    pub fn pad_press(&mut self, d: usize, i: usize, down: bool) {
        if !down { if self.x.t.roll[d] == Some(i) { self.x.t.roll[d] = None; self.decks[d].lp = None; self.send(Cmd::Roll(d, None)); } return; } if self.x.page[d] == 2 { self.pad(i); return; } if self.decks[d].track.is_none() { return; }
        match self.x.page[d] { 0 => self.hotcue(d, i), 1 => match i { 6 => self.loop_key(d, 0.5), 7 => self.loop_key(d, 2.0), _ => self.set_loop(d, PAD_LOOPS[i]) }, 3 => self.jump(d, JUMPS[i].0),
            // Repite mientras se mantiene; al soltar sigue donde iría la canción.
            4 => { self.x.t.roll[d] = Some(i); self.roll(d, ROLLS[i]); }
            _ => if i == 5 { self.tap(d) } else { self.grid(d, |t, p, _| match i { 0 => t.first -= 0.005, 1 => t.first += 0.005, 2 if t.bpm > 50.0 => t.bpm /= 2.0, 3 if t.bpm < 200.0 => t.bpm *= 2.0, 4 => t.first = p, 6 if t.bpm > 40.1 => t.bpm -= 0.1, 7 if t.bpm > 0.0 => t.bpm += 0.1, _ => {} }) } }
    }
    fn tap(&mut self, d: usize) { let now = Instant::now(); let v = &mut self.x.t.taps; if v.last().is_some_and(|t| t.elapsed() > Duration::from_secs(2)) { v.clear(); } v.push(now); let n = v.len(); if n < 4 { self.status = format!("Sigue el ritmo: {n} de 4"); return; } let rate = self.sh.deck[d].rate.get().max(0.1); let bpm = (n - 1) as f64 * 60.0 / now.duration_since(v[0]).as_secs_f64() / rate; if (40.0..=250.0).contains(&bpm) { self.grid(d, |t, p, _| { t.bpm = (bpm * 10.0).round() / 10.0; t.first = p; }); self.status = format!("{bpm:.1} BPM"); } }

    fn loop_block(&mut self, ui: &mut Ui, d: usize, b: Rect, col: Color32) {
        Self::title(ui, b, "LOOP"); let live = self.sh.deck[d].loop_s.get() >= 0.0; if !live && self.decks[d].lp.is_some() && self.sh.cmds.is_empty() && self.frames % 8 == 0 { self.decks[d].lp = None; } let size = if live { self.decks[d].lp.unwrap_or(self.x.loop_size[d]) } else { self.x.loop_size[d] };
        // Tamaño escrito a mano: con el loop puesto lo cambia al momento; si no, queda listo para el botón.
        let mut s = self.x.t.size[d].clone().unwrap_or_else(|| beats(size)); let e = ui.put(r(b.right() - 52.0, b.top() - 3.0, 52.0, 18.0), TextEdit::singleline(&mut s).id(id(["loop-a", "loop-b"][d])).font(font(11.0)).char_limit(8).align(Align2::CENTER_CENTER).margin(egui::Margin { left: 3, right: 3, top: 0, bottom: 0 })).on_hover_text("Escribe los pulsos del loop y pulsa Intro: 3, 1/2, 0,75…");
        if e.gained_focus() { let mut st = egui::text_edit::TextEditState::load(ui.ctx(), e.id).unwrap_or_default(); st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(s.chars().count())))); st.store(ui.ctx(), e.id); }
        if e.has_focus() { self.x.t.size[d] = Some(s); } else if e.lost_focus() { self.x.t.size[d] = None; if !ui.input(|i| i.key_pressed(Key::Escape)) { match typed_beats(&s) { Some(n) if n != size => { self.x.loop_size[d] = n; if live { self.set_loop(d, n); } self.status = format!("Loop {}: {} pulsos", ["A", "B"][d], beats(n)); } Some(_) => {} None => self.status = "El loop va de 1/32 a 64 pulsos: 3, 1/2, 0,75…".into() } } }
        let top = b.top() + 21.0; let h = ((b.bottom() - top - 4.0) / 2.0).min(38.0); let w = b.width(); let s = (w * 0.24).min(44.0); if button_as(ui, r(b.left(), top, s, h), ("menos", d), "‹", Look { font: 15.0, ..hollow() }, "La mitad").clicked() { self.loop_key(d, 0.5); } if button_as(ui, r(b.right() - s, top, s, h), ("mas", d), "›", Look { font: 15.0, ..hollow() }, "El doble").clicked() { self.loop_key(d, 2.0); }
        if button_as(ui, r(b.left() + s + 4.0, top, w - 2.0 * s - 8.0, h), ("loop", d), &beats(size), if live { Look { fill: col, ink: pal().well, strong: true, font: 15.0, ..flat() } } else { Look { font: 15.0, strong: true, ..hollow() } }, "Pulsos del loop. Clic: activar o salir").clicked() { if live { self.end_loop(d); } else { self.set_loop(d, size); } }
        let k = (w - 4.0) / 2.0; let y = top + h + 4.0; let ready = self.x.t.start[d].is_some(); if button_as(ui, r(b.left(), y, k, h), ("in", d), "IN", if ready { Look { fill: mix(pal().panel, col, 0.35), edge: col, strong: true, ..flat() } } else { Look { strong: true, ..hollow() } }, "Marca dónde empieza el loop").clicked() { self.loop_in(d); }
        if button_as(ui, r(b.left() + k + 4.0, y, k, h), ("out", d), "OUT", if live { Look { fill: col, ink: pal().well, strong: true, ..flat() } } else { Look { strong: true, ..hollow() } }, if live { "Salir del loop" } else { "Termina el loop aquí y lo repite" }).clicked() { self.loop_out(d); }
    }
    pub fn loop_in(&mut self, d: usize) { if self.decks[d].track.is_some() { self.x.t.start[d] = Some(self.quant(d, self.pos(d))); self.status = "Inicio marcado: pulsa OUT donde termine".into(); } }
    pub fn loop_out(&mut self, d: usize) { let live = self.sh.deck[d].loop_s.get() >= 0.0; if live { self.end_loop(d); } else if let Some(s) = self.x.t.start[d].take() { let e = self.quant(d, self.pos(d)); let n = ((e - s) / self.beat(d)).round(); if n >= 1.0 { self.decks[d].lp = Some(n); self.x.loop_size[d] = n.clamp(0.125, 64.0); self.send(Cmd::Loop(d, Some((s, e)))); self.send(Cmd::Seek(d, s)); } else { self.status = "El final debe ir después del inicio".into(); } } else { self.status = "Marca antes el inicio con IN".into(); } }
    /// Repite esos pulsos mientras se mantiene; al soltar sigue donde iría la canción.
    pub fn roll(&mut self, d: usize, beats: f64) { let b = self.beat(d); let g = beats.min(1.0) * b; let f = self.first(d); let s = (f + ((self.pos(d) - f) / g + 1e-3).floor() * g).max(0.0); self.decks[d].lp = None; self.send(Cmd::Roll(d, Some((s, s + beats * b)))); }
    pub fn end_loop(&mut self, d: usize) { let s = &self.sh.deck[d]; self.decks[d].last_loop = Some((s.loop_s.get(), s.loop_e.get())); self.decks[d].lp = None; self.send(Cmd::Loop(d, None)); }
    pub fn debug_tools(&self) -> serde_json::Value { serde_json::json!({ "page": self.x.page, "lp": [self.decks[0].lp, self.decks[1].lp], "more": self.decks[0].more.iter().map(|f| f.on).collect::<Vec<_>>(), "size": self.x.loop_size, "hello": self.x.hello, "dj": self.store.dj, "routes": self.routes, "kept": self.store.routes, "draft": self.settings, "warn": self.out.as_ref().map(|o| &o.warn), "theme": self.store.theme, "away": self.x.away.len(), "bank": self.bank_name(), "banks": self.own_banks().into_iter().map(|b| (self.bank_label(b), (b * 8..b * 8 + 8).filter(|k| self.store.sounds.contains_key(k)).count())).collect::<Vec<_>>() }) }
    pub fn forget_loop(&mut self, d: usize) { self.x.t.start[d] = None; self.x.t.roll[d] = None; }
}

#[cfg(test)]
mod tests {
    #[test] fn pulsos_escritos_a_mano() { for (s, b) in [("3", Some(3.0)), ("1/2", Some(0.5)), ("0,75", Some(0.75)), (" 1 1/2 ", Some(1.5)), ("6.5", Some(6.5)), ("3 / 4", Some(0.75)), ("0", None), ("65", None), ("1/0", None), ("-4", None), ("hola", None), ("", None)] { assert_eq!(super::typed_beats(s), b, "{s}"); } }
}
