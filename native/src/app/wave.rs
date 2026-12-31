//! Ondas de los platos: una sola forma que cambia de color según lo que suena, los golpes, los cues y la mezcla en un solo plato.
use super::*;

/// Resumen de la canción a lo ancho del plato: altura y fuerza de cada banda.
#[derive(Clone)]
pub struct Over { pub cols: usize, pub v: Vec<(f32, [f32; 3])> }
/// Lo más alto entre dos puntos de la onda; de cerca, une los puntos en vez de hacer escalones.
fn peak(b: &[u8], from: f64, to: f64) -> f32 {
    let n = b.len(); if from < 0.0 || from >= n as f64 { return 0.0; } let v = if to - from < 1.0 { let i = from as usize; let f = (from - i as f64) as f32; let (x, y) = (b[i] as f32, b[(i + 1).min(n - 1)] as f32); x + (y - x) * f } else { b[from as usize..(to as usize).clamp(from as usize + 1, n)].iter().copied().max().unwrap_or(0) as f32 };
    v / 255.0
}
/// Altura de cada banda, de graves a agudos.
const TALL: [f32; 3] = [1.0, 0.9, 0.8];
/// Lo fuerte de cada banda en esta canción: con eso los graves, que siempre pesan más, no tiñen todo de su color.
pub fn tops(w: &Arc<Wave>) -> [f32; 3] {
    thread_local!(static SEEN: std::cell::RefCell<Vec<(std::sync::Weak<Wave>, [f32; 3])>> = const { std::cell::RefCell::new(vec![]) });
    SEEN.with_borrow_mut(|l| { l.retain(|x| x.0.strong_count() > 0); if let Some(x) = l.iter().find(|x| std::ptr::eq(x.0.as_ptr(), Arc::as_ptr(w))) { return x.1; }
        let t = [0, 1, 2].map(|i| { let b = &w.body[i]; let mut n = [0usize; 256]; for x in b { n[*x as usize] += 1; } let loud: usize = n[9..].iter().sum(); let (mut left, mut v) = (loud / 12, 255); while v > 24 && left >= n[v] { left -= n[v]; v -= 1; } v as f32 }); l.push((Arc::downgrade(w), t)); t })
}
/// Un solo color para lo que suena: con varias a la vez se suman como luces, y con todas queda casi blanco.
pub fn blend(x: [f32; 3], tones: &[Color32; 3], style: u8) -> Color32 {
    let top = x[0].max(x[1]).max(x[2]); if top <= 0.0 { return tones[1]; } let k = x.map(|v| (v / top).powf(5.0)); let sum = k[0] + k[1] + k[2]; let mut c = [0.0f32; 3];
    for (t, k) in tones.iter().zip(k) { for (o, v) in c.iter_mut().zip([t.r(), t.g(), t.b()]) { *o += v as f32 * if style == 1 { k } else { k / sum }; } } let [a, b, z] = c.map(|v| v.min(255.0) as u8); Color32::from_rgb(a, b, z)
}
/// Altura y color de una columna.
pub fn column(w: &Wave, from: f64, to: f64, top: &[f32; 3], tones: &[Color32; 3], style: u8) -> Option<(f32, Color32)> {
    let l = [&w.lo, &w.mi, &w.hi]; let v = (0..3).map(|i| peak(l[i], from, to) * TALL[i]).fold(0.0, f32::max); if v <= 0.0 { return None; }
    let n = w.lo.len(); let (a, e) = ((from.max(0.0) as usize).min(n - 1), (to.ceil().max(1.0) as usize).min(n)); let e = e.max(a + 1); let full = w.body[0].len() == n;
    Some((v, blend([0, 1, 2].map(|i| { let b = if full { &w.body[i] } else { l[i] }; b[a..e].iter().map(|x| *x as f32).sum::<f32>() / (e - a) as f32 / top[i] }), tones, style)))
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
        let z = r(q.right() - 124.0, q.top() + 8.0, 115.0, 24.0); ui.painter().rect(z, 4.0, pal().panel, Stroke::new(1.0, pal().line), StrokeKind::Inside); text(ui, pos2(z.left() + 8.0, z.center().y), Align2::LEFT_CENTER, "Zoom", font(9.5), pal().dim, 40.0); let mut v = (16.0 - self.zoom) / 14.0; if fader(ui, r(z.left() + 40.0, z.top() + 4.0, 68.0, 16.0), "zoom", &mut v, 0.71, false) { self.zoom = 16.0 - v * 14.0; }
    }
    /// Cuánto se separan los golpes de los dos platos, en milisegundos. Nada si no suenan los dos a la par.
    pub fn apart(&self) -> Option<f64> {
        if !(self.playing(0) && self.playing(1)) || self.decks.iter().any(|d| d.track.as_ref().is_none_or(|t| t.bpm <= 0.0)) { return None; } let secs = [0, 1].map(|d| self.beat(d) / self.sr / self.sh.deck[d].rate.get().max(0.1)); if (secs[0] / secs[1] - 1.0).abs() > 0.03 { return None; }
        let ph = [0, 1].map(|d| (self.pos(d) - self.first(d)) / self.beat(d)); let e = ph[1] - ph[0]; Some((e - e.round()) * secs[0] * 1000.0)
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
        let mut m = Mesh::default(); let (b, f) = (self.beat(d), self.first(d));
        let grid = |m: &mut Mesh, b: f64, f: f64, a: f64, e: f64, map: &dyn Fn(f64) -> f64| { let mut i = ((a - f) / b).ceil().max(0.0) as i64; while f + i as f64 * b < e { let bx = at(map(f + i as f64 * b)); let big = i % WIDE == 0; let (w, h, k) = if big { (4.0, 7.0, col) } else { (1.0, 6.0, mix(pal().well, pal().ink, 0.45)) }; for y in [lane.top() + 2.0, lane.bottom() - 2.0 - h] { m.add_colored_rect(r(bx - w / 2.0, y, w, h), k); } i += 1; } };
        grid(&mut m, b, f, from, to.min(k.n).min(end), &|s| s); if let Some((o, bl, ..)) = &next && to > end { let bn = 60.0 / o.k.track.as_ref().unwrap().bpm.max(1.0) * self.sr; let fnx = o.k.track.as_ref().unwrap().first * self.sr; grid(&mut m, bn, fnx, bl.map(from.max(end)), bl.map(to).min(o.k.n), &|s| bl.at + (s - bl.start) / bl.k); }
        let style = self.store.wave % 3; let tones = self.tones(d); let shift = (pos / spp).fract() as f32; let hop = HOP as f64; let tall = hh * 0.5 - 8.0; let top = tops(w); let ntop = next.as_ref().map_or(top, |n| tops(n.2));
        // Las columnas van pegadas a la canción, no a la pantalla: así la onda no tiembla al avanzar.
        let c0 = (pos / spp).floor() as i64; let w2 = (lane.width() / 2.0) as i64 + 1; for c in c0 - w2..c0 + w2 {
            let s = c as f64 * spp; if s < -spp { continue; } let x = x0 + (c - c0) as f32 - shift; let inside = mixed.is_some_and(|b| b.holds(s)); let (ga, gb) = mixed.filter(|_| inside).map_or((1.0, 1.0), |b| b.gains(s));
            if s < end { if let Some((v, k)) = column(w, s / hop, (s + spp) / hop, &top, &tones, style) { let h = v * ga * tall; if h > 0.4 { m.add_colored_rect(r(x, mid - h, 1.0, if inside { h } else { h * 2.0 }), k); } } }
            if let Some((_, b, w, _)) = &next && s >= b.at { let (u, z) = (b.map(s) / hop, b.map(s + spp) / hop); if let Some((v, k)) = column(w, u, z, &ntop, &tones, style) { let h = v * gb * tall; if h > 0.4 { m.add_colored_rect(r(x, if inside { mid } else { mid - h }, 1.0, if inside { h } else { h * 2.0 }), k); } } }
        }
        self.marks(&mut m, d, lane, from, to.min(end), &at); cue_line(&mut m, at(k.cue), lane, 7.0);
        for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { let x = at(c * self.sr); if x > lane.left() - 14.0 && x < lane.right() { m.add_colored_rect(r(x - 0.5, lane.top(), 1.0, hh), CUES[i]); m.add_colored_rect(r(x - 0.5, lane.top(), 12.0, 12.0), CUES[i]); } } } p.add(Shape::mesh(m));
        for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { let x = at(c * self.sr); if x > lane.left() - 14.0 && x < lane.right() { p.text(pos2(x + 5.5, lane.top() + 6.0), Align2::CENTER_CENTER, (i + 1).to_string(), bold(9.5), pal().well); } } }
        if let Some((_, b, _, t)) = &next {
            for s in [b.at, end] { let x = at(s); if x > lane.left() && x < lane.right() { p.vline(x, lane.y_range(), Stroke::new(1.0, pal().hot)); } }
            if at(b.at) < lane.right() { let s = format!("Entra {}", t.title); pill(&p, pos2(at(b.at).max(lane.left() + 4.0) + 6.0, lane.bottom() - 13.0), &s, pal().hot); }
        }
    }
    /// Vista general del plato: la canción entera, los cues y dónde se mezcla. Lo que ya sonó queda apagado.
    pub fn over(&mut self, ui: &mut Ui, d: usize, o: Rect) {
        ui.painter().rect(o, 4.0, pal().well, Stroke::new(1.0, pal().line), StrokeKind::Outside); let (n, pos) = (self.decks[d].n, self.pos(d)); let Some(w) = self.decks[d].wave.clone().filter(|w| !w.lo.is_empty() && n > 0.0) else { return }; let cols = o.width() as usize;
        if self.decks[d].overview.as_ref().is_none_or(|v| v.cols != cols) { let m = w.lo.len(); let top = tops(&w); let av = |b: &[u8], i: usize| { if b.len() != m { return 0.0; } let (a, e) = (i * m / cols, ((i + 1) * m / cols).max(i * m / cols + 1).min(m)); b[a.min(m - 1)..e].iter().map(|x| *x as f32).sum::<f32>() / (e - a).max(1) as f32 };
            let raw: Vec<_> = (0..cols).map(|i| (av(&w.lo, i).max(av(&w.mi, i)).max(av(&w.hi, i)), [0, 1, 2].map(|b| av(&w.body[b], i) / top[b]))).collect(); let most = raw.iter().map(|x| x.0).fold(1.0, f32::max);
            /* A lo largo de la canción todo suena casi siempre: el color sale de lo que cada parte tiene de más o de menos. */ let mean = [0, 1, 2].map(|b| (raw.iter().map(|x: &(f32, [f32; 3])| x.1[b]).sum::<f32>() / cols.max(1) as f32).max(0.01)); let v = raw.into_iter().map(|(h, x)| ((h / most).powf(1.5), [0, 1, 2].map(|b| (x[b] / mean[b]).powf(1.6)))).collect(); self.decks[d].overview = Some(Over { cols, v }); }
        let k = &self.decks[d]; let v = k.overview.as_ref().unwrap(); let at = |s: f64| o.left() + (s / n) as f32 * o.width(); let mut m = Mesh::default(); let (tones, style) = (self.tones(d), self.store.wave % 3); let px = (pos / n * o.width() as f64) as usize; let mid = o.center().y; let tall = o.height() * 0.5 - 2.0;
        for (i, (h, x)) in v.v.iter().enumerate() { let h = h * tall; if h < 0.3 { continue; } let c = blend(*x, &tones, style); m.add_colored_rect(r(o.left() + i as f32, mid - h, 1.0, h * 2.0), if i < px { mix(c, pal().well, 0.62) } else { c }); }
        cue_line(&mut m, at(k.cue), o, 5.0); if let Some(b) = self.x.solo.one.as_ref().filter(|x| x.d == d).and_then(|x| x.plan) { m.add_colored_rect(Rect::from_min_max(pos2(at(b.at), o.top()), pos2(at(b.at + b.len).max(at(b.at) + 3.0), o.bottom())), pal().hot.gamma_multiply(0.45)); m.add_colored_rect(r(at(b.at), o.top(), 1.0, o.height()), pal().hot); }
        if let Some(t) = &k.track { for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { let x = at(c * self.sr); m.add_colored_rect(r(x - 0.5, o.top(), 1.0, o.height()), CUES[i]); for j in 0..5 { let j = j as f32; m.add_colored_rect(r(x - 5.0 + j, o.top() + j, 10.0 - j * 2.0, 1.0), CUES[i]); } } } }
        m.add_colored_rect(r(o.left() + px as f32 - 1.0, o.top(), 2.0, o.height()), pal().ink); ui.painter().add(Shape::mesh(m));
    }
}
/// Aviso corto sobre la onda, con fondo para que se lea siempre.
fn pill(p: &egui::Painter, at: egui::Pos2, s: &str, c: Color32) { let g = p.layout_no_wrap(s.to_string(), bold(9.5), c); let b = Rect::from_min_size(pos2(at.x, at.y - 7.0), vec2(g.size().x + 10.0, 14.0)); p.rect(b, 3.0, pal().well.gamma_multiply(0.9), Stroke::new(1.0, mix(pal().well, c, 0.5)), StrokeKind::Inside); p.galley(pos2(b.left() + 5.0, b.center().y - g.size().y / 2.0), g, c); }

#[cfg(test)]
mod tests {
    use super::*;
    fn wave(f: impl Fn(usize) -> u8, n: usize) -> Wave { let v: Vec<u8> = (0..n).map(f).collect(); Wave { lo: v.clone(), mi: v.clone(), hi: v.clone(), body: [v.clone(), v.clone(), v] } }
    #[test] fn el_color_dice_lo_que_suena() {
        let t = [0, 1, 2].map(|i| { let c = hits::BANDS[i].2; Color32::from_rgb(c[0], c[1], c[2]) }); let c = |x| blend(x, &t, 1); let (g, m, a, all) = (c([1.0, 0.1, 0.1]), c([0.1, 1.0, 0.1]), c([0.1, 0.1, 1.0]), c([1.0, 1.0, 1.0]));
        assert!(g.r() > 200 && g.g() < 90 && g.b() < 90 && m.g() > 200 && m.r() < 90 && a.b() > 200 && a.r() < 110); assert!(all.r() > 230 && all.g() > 230 && all.b() > 230); let y = c([1.0, 0.95, 0.0]); assert!(y.r() > 200 && y.g() > 180 && y.b() < 130); assert_eq!(c([0.0; 3]), t[1]);
        let w = Arc::new(wave(|i| if i % 4 == 0 { 200 } else { 60 }, 1000)); assert_eq!(tops(&w), [200.0; 3]); assert!(column(&w, 990.0, 1400.0, &tops(&w), &t, 1).is_some()); assert!(column(&w, 1000.0, 1001.0, &tops(&w), &t, 1).is_none());
    }
    #[test] fn encuentra_el_silencio_y_no_se_sale() { let w = wave(|i| if (100..900).contains(&i) { 180 } else { 3 }, 1000); assert_eq!(heard(&w), (100.0 * HOP as f64, 900.0 * HOP as f64)); for (a, e) in [(-3.0, -2.0), (999.4, 999.9), (998.0, 1400.0), (1000.0, 1001.0)] { peak(&w.lo, a, e); } }
}
