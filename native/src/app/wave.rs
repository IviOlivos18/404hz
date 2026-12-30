//! Ondas de los platos: detalle por bandas, compases, partes de la canción, avisos y la mezcla en un solo plato.
use super::*;


/// Resumen de la canción a lo ancho del plato: pico y cuerpo de cada banda, y en qué partes se divide.
#[derive(Clone)]
pub struct Over { pub cols: usize, pub v: Vec<[f32; 6]>, pub parts: Vec<Part> }
/// Trozo de la canción, en muestras, y qué es.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part { pub from: f64, pub to: f64, pub kind: Kind }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Intro, Soft, Full, Out }
impl Kind {
    pub fn name(self) -> &'static str { match self { Kind::Intro => "INTRO", Kind::Soft => "SUAVE", Kind::Full => "FUERTE", Kind::Out => "FINAL" } }
    pub fn color(self) -> Color32 { let p = pal(); match self { Kind::Full => p.hot, Kind::Soft => mix(p.panel, p.ink, 0.62), _ => mix(p.panel, p.ink, 0.3) } }
}
const PHRASE: f64 = 16.0;
/// Altura de cada banda, de graves a agudos.
const TALL: [f32; 3] = [1.0, 0.85, 0.65];

/// Compara la fuerza de cada frase de 16 tiempos con la de las más fuertes de la canción.
pub fn parts(w: &Wave, n: f64, beat: f64, first: f64) -> Vec<Part> {
    let hop = HOP as f64; let len = beat * PHRASE; if beat < 1000.0 || n < len * 4.0 || w.body[0].len() != w.lo.len() { return vec![]; } let mut at = first.rem_euclid(len); if at > len * 0.5 { at -= len; }
    let mut l: Vec<(f64, f64, f32)> = vec![]; while at < n { let (a, e) = (at.max(0.0), (at + len).min(n)); let (i, j) = ((a / hop) as usize, ((e / hop) as usize).min(w.lo.len())); if j > i { let av = |b: &[u8]| b[i..j].iter().map(|x| *x as f32).sum::<f32>() / (j - i) as f32; l.push((a, e, av(&w.body[0]) * 0.65 + av(&w.body[1]) * 0.35)); } at += len; }
    let mut top: Vec<f32> = l.iter().map(|x| x.2).collect(); top.sort_by(f32::total_cmp); let Some(top) = top.get(top.len() * 85 / 100).copied().filter(|t| *t > 0.0) else { return vec![] };
    let mut out: Vec<Part> = vec![]; for (from, to, v) in l { let kind = if v > top * 0.76 { Kind::Full } else { Kind::Soft }; match out.last_mut() { Some(p) if p.kind == kind => p.to = to, _ => out.push(Part { from, to, kind }) } }
    if out.len() > 1 { if out[0].kind == Kind::Soft { out[0].kind = Kind::Intro; } if let Some(p) = out.last_mut() && p.kind == Kind::Soft { p.kind = Kind::Out; } } out
}
/// Lo más alto entre dos puntos de la onda; de cerca, une los puntos en vez de hacer escalones.
fn peak(b: &[u8], from: f64, to: f64) -> f32 {
    let n = b.len(); if from < 0.0 || from >= n as f64 { return 0.0; } let v = if to - from < 1.0 { let i = from as usize; let f = (from - i as f64) as f32; let (x, y) = (b[i] as f32, b[(i + 1).min(n - 1)] as f32); x + (y - x) * f } else { b[from as usize..(to as usize).clamp(from as usize + 1, n)].iter().copied().max().unwrap_or(0) as f32 };
    // La onda guarda la raíz del volumen: así se recupera parte del contraste entre lo suave y lo fuerte.
    (v / 255.0).powf(1.15)
}
/// Las capas de una columna: de cada banda, el pico apagado y su cuerpo. La más alta va detrás, así ninguna tapa a otra.
pub fn layers(w: &Wave, from: f64, to: f64, tones: &[Color32; 3], style: u8, put: &mut impl FnMut(f32, Color32)) {
    let full = w.body[0].len() == w.lo.len(); let mut l = [(0.0f32, Color32::TRANSPARENT); 6]; for (i, b) in [&w.lo, &w.mi, &w.hi].into_iter().enumerate().take(if style == 2 { 1 } else { 3 }) { let v = peak(b, from, to) * TALL[i]; if full { l[i * 2] = (v, mix(pal().well, tones[i], 0.55)); l[i * 2 + 1] = (peak(&w.body[i], from, to) * TALL[i], tones[i]); } else { l[i * 2] = (v, tones[i]); } }
    l.sort_by(|a, b| b.0.total_cmp(&a.0)); for (v, k) in l { if v > 0.0 { put(v, k); } }
}
/// Última y primera parte que se oyen, en muestras: el silencio de las puntas no cuenta.
pub fn heard(w: &Wave) -> (f64, f64) { let on = |i: &usize| w.lo[*i].max(w.mi[*i]).max(w.hi[*i]) > 20; let n = w.lo.len(); ((0..n).find(on).unwrap_or(0) as f64 * HOP as f64, (0..n).rev().find(on).map_or(n, |i| i + 1) as f64 * HOP as f64) }

impl App {
    pub fn waves(&mut self, ui: &mut Ui, q: Rect) {
        ui.painter().rect_filled(q, 6.0, pal().well); let area = Rect::from_min_max(pos2(q.left() + 34.0, q.top() + 1.0), q.max - vec2(1.0, 1.0));
        // Con Automix en un solo plato y el otro vacío, la onda que se usa se lleva casi todo el alto.
        let big = self.x.solo.one.as_ref().map(|o| o.d).filter(|d| self.decks[1 - d].track.is_none()); let cut = area.top() + area.height() * match big { Some(0) => 0.8, Some(_) => 0.2, _ => 0.5 }; let rows = [Rect::from_min_max(area.min, pos2(area.right(), cut)), Rect::from_min_max(pos2(area.left(), cut), area.max)];
        for d in 0..2 { self.lane(ui, d, rows[d], q.left()); }
        for d in 0..2 { self.drop_zone(ui, d, rows[d].with_min_x(q.left()), false); }
        let c = middle(ui, area.center().x); let mut m = Mesh::default(); for s in [-1.5, 0.5] { m.add_colored_rect(r(c + s, area.top(), 1.0, area.height()), pal().bg.gamma_multiply(0.45)); } m.add_colored_rect(r(c - 0.5, area.top(), 1.0, area.height()), pal().ink); ui.painter().add(Shape::mesh(m)); ui.painter().hline(area.x_range(), cut, Stroke::new(1.0, pal().bg)); ui.painter().rect_stroke(q, 6.0, Stroke::new(1.0, pal().line), StrokeKind::Inside);
        self.phase(ui, pos2(c, cut));
        let z = r(q.right() - 124.0, q.top() + 8.0, 115.0, 24.0); ui.painter().rect(z, 4.0, pal().panel, Stroke::new(1.0, pal().line), StrokeKind::Inside); text(ui, pos2(z.left() + 8.0, z.center().y), Align2::LEFT_CENTER, "Zoom", font(9.5), pal().dim, 40.0); let mut v = (16.0 - self.zoom) / 14.0; if fader(ui, r(z.left() + 40.0, z.top() + 4.0, 68.0, 16.0), "zoom", &mut v, 0.71, false) { self.zoom = 16.0 - v * 14.0; }
    }
    /// Cuánto se separan los golpes de los dos platos, en milisegundos. Nada si no suenan los dos a la par.
    pub fn apart(&self) -> Option<f64> {
        if !(self.playing(0) && self.playing(1)) || self.decks.iter().any(|d| d.track.as_ref().is_none_or(|t| t.bpm <= 0.0)) { return None; } let secs = [0, 1].map(|d| self.beat(d) / self.sr / self.sh.deck[d].rate.get().max(0.1)); if (secs[0] / secs[1] - 1.0).abs() > 0.03 { return None; }
        let ph = [0, 1].map(|d| (self.pos(d) - self.first(d)) / self.beat(d)); let e = ph[1] - ph[0]; Some((e - e.round()) * secs[0] * 1000.0)
    }
    /// Medidor entre las dos ondas: en el centro, los golpes caen juntos.
    fn phase(&self, ui: &Ui, c: egui::Pos2) {
        let Some(ms) = self.apart() else { return }; let good = ms.abs() < 12.0; let k = if good { Color32::from_rgb(0xa8, 0xd4, 0x6f) } else { pal().hot }; let b = Rect::from_center_size(c, vec2(128.0, 13.0)); let p = ui.painter(); p.rect(b, 3.0, pal().panel, Stroke::new(1.0, pal().line), StrokeKind::Outside);
        p.vline(c.x, b.y_range(), Stroke::new(1.0, pal().dim)); let x = c.x + (ms / 120.0).clamp(-1.0, 1.0) as f32 * 58.0; p.rect_filled(r(x - 3.0, b.top() + 1.0, 6.0, 11.0), 1.0, k);
        let s = if good { "Cuadrados".to_string() } else { format!("B {} {:.0} ms", if ms > 0.0 { "adelantado" } else { "atrasado" }, ms.abs()) }; pill(p, pos2(b.right() + 8.0, c.y), &s, k);
    }
    fn lane(&mut self, ui: &mut Ui, d: usize, lane: Rect, left: f32) {
        let hh = lane.height(); let col = pal().col[d]; ui.painter().rect_filled(r(left, lane.top(), 34.0, hh - 1.0), 4.0, pal().panel); ui.painter().rect_filled(r(left + 1.0, lane.top(), 2.0, hh - 1.0), 0.0, col); let key = self.decks[d].track.as_ref().map(|t| t.key.clone()).filter(|k| !k.is_empty()); let cy = lane.center().y;
        text(ui, pos2(left + 17.0, cy - if key.is_some() { 7.0 } else { 0.0 }), Align2::CENTER_CENTER, ["A", "B"][d], bold(13.0), col, 20.0); if let Some(k) = key { text(ui, pos2(left + 18.0, cy + 9.0), Align2::CENTER_CENTER, &k, mono(9.0), pal().dim, 30.0); }
        let x = ui.interact(lane, ui.scope_id().with(("onda", d)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab); let rate = self.sh.deck[d].rate.get().max(0.1); let spp = self.zoom as f64 * self.sr * rate / lane.width() as f64;
        if x.hovered() { let w = ui.input(|i| i.smooth_scroll_delta().y); self.zoom = (self.zoom * (1.0 - w * 0.002)).clamp(2.0, 16.0); }
        if x.drag_started() { self.grab(ui, d); } if x.dragged() { let dx = -x.drag_delta().x as f64 * spp; if self.decks[d].scratching { self.send(Cmd::Drag(d, dx)); } else { self.slide(d, dx * 0.25); } } if x.drag_stopped() { self.drop_it(d); }
        let p = ui.painter().with_clip_rect(lane); let k = &self.decks[d]; let (Some(w), Some(t)) = (&k.wave, &k.track) else { return }; let pos = self.pos(d); let x0 = middle(ui, lane.center().x); let mid = lane.center().y; let at = |s: f64| x0 + ((s - pos) / spp) as f32; let half = lane.width() as f64 / 2.0 * spp; let (from, to) = (pos - half, pos + half);
        // Con Automix en este plato, la que entra ocupa la mitad de abajo mientras se mezclan, y después la onda entera.
        let next = self.x.solo.one.as_ref().filter(|o| o.d == d).and_then(|o| Some((o, o.plan?, o.k.wave.as_ref()?, o.k.track.as_ref()?))); let mixed = next.as_ref().map(|n| n.1); let end = mixed.map_or(k.n, |b| b.at + b.len);
        let (ls, le) = (self.sh.deck[d].loop_s.get(), self.sh.deck[d].loop_e.get()); if ls >= 0.0 { p.rect_filled(Rect::from_x_y_ranges(at(ls)..=at(le), lane.y_range()), 0.0, col.gamma_multiply(0.22)); }
        if let Some(b) = mixed { p.rect_filled(Rect::from_x_y_ranges(at(b.at)..=at(end), lane.y_range()), 0.0, pal().hot.gamma_multiply(0.1)); }
        let mut m = Mesh::default(); let mut nums: Vec<(f32, i64)> = vec![]; let (b, f) = (self.beat(d), self.first(d)); let room = 4.0 * b / spp; let every = if room > 40.0 { 4 } else { 16 };
        let mut grid = |m: &mut Mesh, b: f64, f: f64, a: f64, e: f64, map: &dyn Fn(f64) -> f64| { let mut i = ((a - f) / b).ceil().max(0.0) as i64; while f + i as f64 * b < e { let bx = at(map(f + i as f64 * b)); let big = i % WIDE == 0; m.add_colored_rect(r(bx - 0.5, lane.top(), 1.0, hh), mix(pal().well, pal().ink, if big { 0.4 } else { 0.14 })); let (w, h) = if big { (3.0, 8.0) } else { (1.0, 5.0) }; for y in [lane.top() + 2.0, lane.bottom() - 5.0 - h] { m.add_colored_rect(r(bx - w / 2.0, y, w, h), col); } if i % every == 0 { nums.push((bx, i / 4 + 1)); } i += 1; } };
        grid(&mut m, b, f, from, to.min(k.n).min(end), &|s| s); if let Some((o, bl, ..)) = &next && to > end { let bn = 60.0 / o.k.track.as_ref().unwrap().bpm.max(1.0) * self.sr; let fnx = o.k.track.as_ref().unwrap().first * self.sr; grid(&mut m, bn, fnx, bl.map(from.max(end)), bl.map(to).min(o.k.n), &|s| bl.at + (s - bl.start) / bl.k); }
        let style = self.store.wave % 3; let tones = self.tones(d); let shift = (pos / spp).fract() as f32; let hop = HOP as f64; let tall = hh * 0.5 - 6.0;
        // Las columnas van pegadas a la canción, no a la pantalla: así la onda no tiembla al avanzar.
        let c0 = (pos / spp).floor() as i64; let w2 = (lane.width() / 2.0) as i64 + 1; for c in c0 - w2..c0 + w2 {
            let s = c as f64 * spp; if s < -spp { continue; } let x = x0 + (c - c0) as f32 - shift; let inside = mixed.is_some_and(|b| b.holds(s)); let (ga, gb) = mixed.filter(|_| inside).map_or((1.0, 1.0), |b| b.gains(s));
            if s < end { layers(w, s / hop, (s + spp) / hop, &tones, style, &mut |v, k| { let h = v * ga * tall; if h > 0.4 { m.add_colored_rect(r(x, mid - h, 1.0, if inside { h } else { h * 2.0 }), k); } }); }
            if let Some((_, b, w, _)) = &next && s >= b.at { let (u, z) = (b.map(s) / hop, b.map(s + spp) / hop); layers(w, u, z, &tones, style, &mut |v, k| { let h = v * gb * tall; if h > 0.4 { m.add_colored_rect(r(x, if inside { mid } else { mid - h }, 1.0, if inside { h } else { h * 2.0 }), k); } }); }
        }
        self.marks(&mut m, d, lane, from, to.min(end), &at); cue_line(&mut m, at(k.cue), lane, 7.0);
        // Partes de la canción, en una tira al pie.
        let list = k.overview.as_ref().map_or(&[][..], |o| &o.parts); for q in list.iter().filter(|q| q.to > from && q.from < to.min(end)) { m.add_colored_rect(Rect::from_min_max(pos2(at(q.from).max(lane.left()) + 1.0, lane.bottom() - 4.0), pos2(at(q.to.min(end)).min(lane.right()), lane.bottom() - 1.0)), q.kind.color()); }
        for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { let x = at(c * self.sr); if x > lane.left() - 14.0 && x < lane.right() { m.add_colored_rect(r(x - 0.5, lane.top(), 1.0, hh), CUES[i]); m.add_colored_rect(r(x - 0.5, lane.top(), 12.0, 12.0), CUES[i]); } } } p.add(Shape::mesh(m));
        for (x, n) in nums { p.text(pos2(x + 4.0, lane.top() + 1.0), Align2::LEFT_TOP, n.to_string(), font(9.0), mix(pal().well, pal().ink, 0.72)); }
        for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { let x = at(c * self.sr); if x > lane.left() - 14.0 && x < lane.right() { p.text(pos2(x + 5.5, lane.top() + 6.0), Align2::CENTER_CENTER, (i + 1).to_string(), bold(9.5), pal().well); } } }
        for q in list.iter().filter(|q| q.to > from && q.from < to.min(end)) { let (a, e) = (at(q.from).max(lane.left()), at(q.to.min(end)).min(lane.right())); if e - a > 60.0 && mixed.is_none_or(|b| a + 60.0 < at(b.at)) { p.text(pos2(a + 6.0, lane.bottom() - 5.0), Align2::LEFT_BOTTOM, q.kind.name(), bold(8.5), readable(q.kind.color())); } }
        if ls >= 0.0 { let s = self.decks[d].lp.map_or("LOOP".into(), |b| format!("LOOP {}", tools::beats(b))); pill(&p, pos2(at(ls).max(lane.left() + 4.0) + 2.0, mid), &s, col); }
        if let Some((o, b, _, t)) = &next {
            // Cómo baja una y sube la otra.
            let line = |f: &dyn Fn(f64) -> f32| (0..=32).map(|i| { let s = b.at + b.len * i as f64 / 32.0; pos2(at(s), f(s)) }).collect::<Vec<_>>(); if at(end) > lane.left() && at(b.at) < lane.right() { let s = Stroke::new(1.5, pal().ink); p.add(Shape::line(line(&|s| mid - b.gains(s).0 * (tall + 2.0)), s)); p.add(Shape::line(line(&|s| mid + b.gains(s).1 * (tall + 2.0)), Stroke::new(1.5, pal().hot))); p.hline(at(b.at)..=at(end), mid, Stroke::new(1.0, pal().ink.gamma_multiply(0.6))); for s in [b.at, end] { p.vline(at(s), lane.y_range(), Stroke::new(1.0, pal().hot)); } }
            if at(b.at) < lane.right() { let s = format!("Entra {} · {:.1} → {:.1} BPM", t.title, t.bpm, t.bpm * b.k * rate); pill(&p, pos2(at(b.at).max(lane.left() + 4.0) + 6.0, lane.bottom() - 13.0), &s, pal().hot); }
            if !o.live && pos < b.at { let secs = (b.at - pos) / self.sr / rate; let beats = ((b.at - pos) / self.beat(d)).ceil(); pill(&p, pos2(lane.left() + 8.0, mid), &if beats <= 64.0 { format!("Mezcla en {beats:.0} tiempos") } else { format!("Mezcla en {}", clock(secs)) }, pal().hot); }
        } else if let Some((i, c)) = t.cues.iter().enumerate().filter_map(|(i, c)| c.map(|c| (i, c * self.sr))).filter(|c| c.1 > pos + self.beat(d) * 0.5 && c.1 < pos + self.beat(d) * 64.0).min_by(|a, b| a.1.total_cmp(&b.1)) && self.playing(d) { pill(&p, pos2(lane.left() + 8.0, mid), &format!("Cue {} en {:.0} tiempos", i + 1, ((c - pos) / self.beat(d)).ceil()), CUES[i]); }
    }
    /// Vista general del plato: la canción entera, sus partes, los minutos, los cues y dónde se mezcla.
    pub fn over(&mut self, ui: &mut Ui, d: usize, o: Rect) {
        ui.painter().rect(o, 4.0, pal().well, Stroke::new(1.0, pal().line), StrokeKind::Outside); let (n, pos) = (self.decks[d].n, self.pos(d)); let Some(w) = self.decks[d].wave.clone().filter(|w| !w.lo.is_empty() && n > 0.0) else { return }; let cols = o.width() as usize;
        if self.decks[d].overview.as_ref().is_none_or(|v| v.cols != cols) { let m = w.lo.len(); let av = |b: &[u8], i: usize| { if b.len() != m { return 0.0; } let (a, e) = (i * m / cols, ((i + 1) * m / cols).max(i * m / cols + 1).min(m)); b[a.min(m - 1)..e].iter().map(|x| *x as f32).sum::<f32>() / (e - a).max(1) as f32 / 255.0 }; let v = (0..cols).map(|i| [av(&w.lo, i) * 1.25, av(&w.body[0], i) * 1.25, av(&w.mi, i), av(&w.body[1], i), av(&w.hi, i) * 0.8, av(&w.body[2], i) * 0.8]).collect(); let parts = parts(&w, n, self.beat(d), self.first(d)); self.decks[d].overview = Some(Over { cols, v, parts }); }
        let k = &self.decks[d]; let v = k.overview.as_ref().unwrap(); let at = |s: f64| o.left() + (s / n) as f32 * o.width(); let mut m = Mesh::default(); let tones = self.tones(d); let px = (pos / n * o.width() as f64) as usize; let base = o.bottom() - 4.0; let tall = o.height() - 5.0;
        for (i, b) in v.v.iter().enumerate() { for (j, v) in b.iter().enumerate() { let h = (v * tall).min(tall); if h < 0.4 { continue; } let c = if j % 2 == 0 { mix(pal().well, tones[j / 2], 0.5) } else { tones[j / 2] }; m.add_colored_rect(r(o.left() + i as f32, base - h, 1.0, h), if i < px { mix(c, pal().well, 0.62) } else { c }); } }
        for q in &v.parts { m.add_colored_rect(Rect::from_min_max(pos2(at(q.from), o.bottom() - 3.0), pos2(at(q.to) - 1.0, o.bottom())), q.kind.color()); } let mins = (n / self.sr / 60.0) as usize; if mins <= 30 { for i in 1..=mins { m.add_colored_rect(r(at(i as f64 * 60.0 * self.sr), base - 4.0, 1.0, 4.0), pal().ink); } }
        cue_line(&mut m, at(k.cue), o, 5.0); if let Some(b) = self.x.solo.one.as_ref().filter(|x| x.d == d).and_then(|x| x.plan) { m.add_colored_rect(Rect::from_min_max(pos2(at(b.at), o.top()), pos2(at(b.at + b.len).max(at(b.at) + 3.0), o.bottom())), pal().hot.gamma_multiply(0.45)); m.add_colored_rect(r(at(b.at), o.top(), 1.0, o.height()), pal().hot); } ui.painter().add(Shape::mesh(m));
        if let Some(t) = &k.track { for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { let b = r(at(c * self.sr) - 1.0, o.top(), 9.0, 10.0); ui.painter().rect_filled(b, 0.0, CUES[i]); ui.painter().text(b.center(), Align2::CENTER_CENTER, (i + 1).to_string(), bold(8.5), pal().well); } } } ui.painter().rect_filled(r(o.left() + px as f32 - 1.0, o.top(), 2.0, o.height()), 0.0, pal().ink);
    }
}
/// Aviso corto sobre la onda, con fondo para que se lea siempre.
fn pill(p: &egui::Painter, at: egui::Pos2, s: &str, c: Color32) { let g = p.layout_no_wrap(s.to_string(), bold(9.5), c); let b = Rect::from_min_size(pos2(at.x, at.y - 7.0), vec2(g.size().x + 10.0, 14.0)); p.rect(b, 3.0, pal().well.gamma_multiply(0.9), Stroke::new(1.0, mix(pal().well, c, 0.5)), StrokeKind::Inside); p.galley(pos2(b.left() + 5.0, b.center().y - g.size().y / 2.0), g, c); }

#[cfg(test)]
mod tests {
    use super::*;
    fn wave(f: impl Fn(usize) -> u8, n: usize) -> Wave { let v: Vec<u8> = (0..n).map(f).collect(); Wave { lo: v.clone(), mi: v.clone(), hi: v.clone(), body: [v.clone(), v.clone(), v] } }
    /// Entrada floja, golpe, respiro, golpe y final flojo; con el pulso a 120 cada frase dura ocho segundos.
    #[test] fn separa_las_partes() {
        let beat = 24000.0; let phrase = (beat * 16.0 / HOP as f64) as usize; let w = wave(|i| [40, 200, 200, 60, 200, 200, 50][(i / phrase).min(6)], phrase * 7); let l = parts(&w, (phrase * 7 * HOP) as f64, beat, 0.0);
        assert_eq!(l.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Intro, Kind::Full, Kind::Soft, Kind::Full, Kind::Out]); assert!(parts(&w, 0.0, beat, 0.0).is_empty());
    }
    #[test] fn encuentra_el_silencio_y_no_se_sale() { let w = wave(|i| if (100..900).contains(&i) { 180 } else { 3 }, 1000); assert_eq!(heard(&w), (100.0 * HOP as f64, 900.0 * HOP as f64)); for (a, e) in [(-3.0, -2.0), (999.4, 999.9), (998.0, 1400.0), (1000.0, 1001.0)] { peak(&w.lo, a, e); } }
}
