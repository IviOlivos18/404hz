//! Pestañas Scratch y Master del mezclador, Remixes, Karaoke y Clon del panel lateral, menú de vista y Sandbox.
use super::*;
use crate::dsp::FxSet;
use super::side::PARTS;
use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Singer { pub name: String, pub path: PathBuf, pub sung: bool }
/// Lo que había en la mesa al abrir Sandbox, para volver a ello.
pub struct Trial { decks: [Deck; 2], xf: f32, master: f32, padvol: f32 }
#[derive(Default)]
pub struct Panels { pub mix: usize, pub trial: Option<Trial>, pub mfx: FxSet, mute: [bool; 2], cut: bool, pub karaoke: bool, go: bool, last: usize, name: String, clone: Option<(String, Vec<Track>)>, like: Option<((PathBuf, u64), Vec<Track>, usize)> }
pub const TABS: [&str; 7] = ["Lista", "Remixes", "Sampler", "Automix", "Karaoke", "Clon", "Sonaron"];
pub const WAVE_STYLES: [&str; 3] = ["Capas", "Espectro", "Pulsos"];
const RED: Color32 = Color32::from_rgb(0xe8, 0x50, 0x5b);
/// Título sin paréntesis ni palabras de versión, para reconocer la misma canción.
fn stem(s: &str) -> String {
    let mut depth = 0; let plain: String = s.to_lowercase().chars().filter_map(|c| match c { '(' | '[' => { depth += 1; Some(' ') } ')' | ']' => { depth = (depth - 1).max(0); Some(' ') } _ if depth > 0 => None, c if c.is_alphanumeric() => Some(c), _ => Some(' ') }).collect();
    plain.split_whitespace().take_while(|w| !["feat", "ft"].contains(w)).filter(|w| !["remix", "mix", "edit", "version", "versión", "extended", "original", "bootleg", "remaster", "remastered", "radio", "club"].contains(w)).collect::<Vec<_>>().join(" ")
}
fn icon(ui: &Ui, i: usize, c: egui::Pos2, k: Color32) {
    let p = ui.painter(); let s = Stroke::new(1.5, k); let l = |a: (f32, f32), b: (f32, f32)| { p.line_segment([c + vec2(a.0, a.1), c + vec2(b.0, b.1)], s); };
    match i {
        0 => for y in [-5.0, 0.0, 5.0] { p.circle_filled(c + vec2(-7.0, y), 1.4, k); l((-3.0, y), (8.0, y)); },
        1 => { l((-7.0, 0.0), (0.0, 0.0)); l((0.0, 0.0), (6.0, -5.0)); l((0.0, 0.0), (6.0, 5.0)); for (x, y) in [(-7.0, 0.0), (7.0, -5.5), (7.0, 5.5)] { p.circle_filled(c + vec2(x, y), 2.3, k); } }
        2 => for x in [-7.0, -1.0, 5.0] { for y in [-5.0, 1.5] { p.rect_filled(r(c.x + x - 1.0, c.y + y - 1.0, 4.5, 4.5), 1.0, k); } },
        3 => { for m in [-1.0, 1.0] { l((-8.0, 4.0 * m), (-3.0, 4.0 * m)); l((-3.0, 4.0 * m), (3.0, -4.0 * m)); l((3.0, -4.0 * m), (8.0, -4.0 * m)); l((8.0, -4.0 * m), (5.5, -4.0 * m - 2.5)); l((8.0, -4.0 * m), (5.5, -4.0 * m + 2.5)); } }
        4 => { p.circle_filled(c + vec2(3.5, -3.5), 4.0, k); p.line_segment([c + vec2(0.5, -0.5), c + vec2(-6.0, 6.5)], Stroke::new(3.0, k)); }
        5 => { p.rect_stroke(r(c.x - 7.0, c.y - 6.0, 9.0, 9.0), 1.5, s, StrokeKind::Middle); p.rect_filled(r(c.x - 2.0, c.y - 2.0, 9.5, 9.5), 1.5, k); }
        _ => { p.circle_stroke(c, 5.5, Stroke::new(1.3, k)); l((0.0, 0.0), (0.0, -3.0)); l((0.0, 0.0), (2.5, 1.5)); }
    }
}

impl App {
    // ---- Vista ----
    /// Vista, paneles y ondas: en el botón PRO y en Configuración.
    pub fn view_options(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| for (i, (s, _)) in VIEWS.iter().enumerate() { if ui.selectable_label(self.store.view % 3 == i, *s).clicked() { self.store.view = i; self.touch(); } }); ui.add_space(4.0); let v = self.store.view % 3;
        ui.weak("Mostrar"); for (bit, s) in PARTS { let mut on = self.store.off[v] & bit == 0; if ui.checkbox(&mut on, s).changed() { self.store.off[v] ^= bit; self.touch(); } }
        ui.add_space(4.0); ui.weak("Ondas"); ui.horizontal(|ui| for (i, s) in WAVE_STYLES.iter().enumerate() { if ui.selectable_label(self.store.wave as usize % 3 == i, *s).clicked() { self.store.wave = i as u8; self.touch(); } }); ui.horizontal(|ui| for (i, s) in [(1, "Bajas"), (0, "Normales"), (2, "Altas")] { if ui.selectable_label(self.store.wave_h == i, s).clicked() { self.store.wave_h = i; self.touch(); } });
        let mut on = !self.store.no_marks; if ui.checkbox(&mut on, "Marcar los golpes").changed() { self.store.no_marks = !on; self.touch(); }
        ui.add_space(4.0); if ui.button("Restablecer vista").clicked() { self.store.off[v] = VIEWS[v].1; (self.store.wave, self.store.wave_h) = (1, 0); self.touch(); }
    }
    pub fn view_menu(&mut self, ui: &mut Ui, q: Rect) {
        let x = button_as(ui, q, "vista", "", hollow(), "Elegir la vista y qué paneles se muestran"); text(ui, pos2(q.left() + 12.0, q.center().y), Align2::LEFT_CENTER, &VIEWS[self.store.view % 3].0.to_uppercase(), bold(11.0), pal().ink, q.width() - 30.0); tri(ui, pos2(q.right() - 13.0, q.center().y), 3.6, 1, pal().ink);
        egui::Popup::menu(&x).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(250.0).show(|ui| { ui.set_width(250.0); self.view_options(ui); if ui.button("Colores y temas…").clicked() { self.settings = true; self.x.tab = 6; ui.close(); } });
    }

    // ---- Mezclador ----
    pub fn mixer(&mut self, ui: &mut Ui, q: Rect) {
        panel(ui, q, None); let w = (q.width() - 16.0) / 4.0; for (i, s) in ["AUDIO", "VÍDEO", "SCRATCH", "MASTER"].iter().enumerate() { let b = r(q.left() + 8.0 + i as f32 * w, q.top() + 3.0, w, 27.0); let x = ui.interact(b, ui.scope_id().with(("mesa", i)), Sense::click()); let on = self.x.p.mix == i; text(ui, b.center(), Align2::CENTER_CENTER, s, bold(10.0), if on || x.hovered() { pal().ink } else { pal().dim }, w); if on { ui.painter().rect_filled(r(b.left() + 8.0, b.bottom() - 2.0, w - 16.0, 2.0), 0.0, pal().hot); } if x.clicked() { self.x.p.mix = i; } }
        let a = Rect::from_min_max(pos2(q.left() + 12.0, q.top() + 38.0), q.max - vec2(12.0, 10.0)); match self.x.p.mix { 0 => self.mix_audio(ui, q), 1 => self.mix_video(ui, a), 2 => self.mix_scratch(ui, a), _ => self.mix_master(ui, a) }
    }
    fn mix_scratch(&mut self, ui: &mut Ui, a: Rect) {
        let low = 104.0; let wh = a.height() - low; let half = (a.width() - 72.0) / 2.0;
        for d in 0..2 {
            let col = pal().col[d]; let (fx, lx) = if d == 0 { (a.left(), a.left() + 34.0) } else { (a.right() - 28.0, a.left() + 38.0 + half) }; let mut v = self.decks[d].vol; if fader(ui, r(fx, a.top(), 28.0, wh), ("svo", d), &mut v, 1.0, false) { self.set_ctl(["A.vol", "B.vol"][d], v); }
            // Onda vertical: lo que viene está arriba y baja hacia la línea.
            let lane = r(lx, a.top(), half, wh); ui.painter().rect(lane, 4.0, pal().well, Stroke::new(1.0, pal().line), StrokeKind::Inside); let x = ui.interact(lane, ui.scope_id().with(("vertical", d)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab); let spp = 3.0 * self.sr * self.sh.deck[d].rate.get().max(0.1) / wh as f64;
            if x.drag_started() { self.send(Cmd::Scratch(d, true)); self.decks[d].scratching = true; } if x.dragged() { self.send(Cmd::Drag(d, x.drag_delta().y as f64 * spp)); } if x.drag_stopped() { self.send(Cmd::Scratch(d, false)); self.decks[d].scratching = false; }
            let (mid, cy) = (lane.center().x, middle(ui, lane.center().y)); if let (Some(w), Some(_)) = (&self.decks[d].wave, &self.decks[d].track) { let p = ui.painter().with_clip_rect(lane.shrink(1.0)); let pos = self.pos(d); let mut m = Mesh::default(); let c0 = (pos / spp).floor() as i64; let shift = (pos / spp).fract() as f32; let h2 = (wh / 2.0) as i64 + 1; let tones = self.tones(d); let top = wave::tops(w);
                let (b, f) = (self.beat(d), self.first(d)); let reach = wh as f64 / 2.0 * spp; let mut i = ((pos - reach - f) / b).ceil().max(0.0); while f + i * b < (pos + reach).min(self.decks[d].n) { let y = cy - ((f + i * b - pos) / spp) as f32; let big = i as i64 % WIDE == 0; m.add_colored_rect(r(lane.left(), y - 0.5, half, 1.0), mix(pal().well, pal().ink, if big { 0.4 } else { 0.14 })); let (l, h) = if big { (8.0, 1.5) } else { (4.0, 0.5) }; for x in [lane.left() + 1.0, lane.right() - 1.0 - l] { m.add_colored_rect(r(x, y - h, l, h * 2.0), col); } i += 1.0; }
                for c in c0 - h2..c0 + h2 { let y = cy - (c - c0) as f32 + shift; let hop = HOP as f64; if let Some((v, k)) = wave::column(w, c as f64 * spp / hop, (c + 1) as f64 * spp / hop, &top, &tones, self.store.wave % 3) { let v = v * 0.46 * half; if v > 0.4 { m.add_colored_rect(r(mid - v, y - 1.0, v * 2.0, 1.0), k); } } } if let Some(t) = &self.decks[d].track { for (i, c) in t.cues.iter().enumerate() { if let Some(c) = c { m.add_colored_rect(r(lane.left(), cy - ((c * self.sr - pos) / spp) as f32 - 0.5, half, 1.0), CUES[i]); } } } m.add_colored_rect(r(lane.left(), cy - 0.5, half, 1.0), pal().ink); p.add(Shape::mesh(m)); }
            text(ui, lane.min + vec2(9.0, 11.0), Align2::CENTER_CENTER, ["A", "B"][d], bold(11.0), col, 16.0);
            let y = a.bottom() - low + 8.0; let k = (a.width() - 6.0) / 2.0; let bx = a.left() + d as f32 * (k + 6.0); let s = self.decks[d].sync; if button(ui, r(bx, y, k * 0.36, 24.0), ("ssy", d), "Sync", s.then_some(pal().hot), "Mantiene el plato igualado con el otro").clicked() { self.sync(d); }
            let m = self.x.p.mute[d]; if button(ui, r(bx + k * 0.36 + 5.0, y, k * 0.64 - 5.0, 24.0), ("smu", d), "Mudo atrás", m.then_some(col), "No suena cuando el disco va hacia atrás").clicked() { self.x.p.mute[d] = !m; self.send(Cmd::MuteBack(d, !m)); }
            if button(ui, r(bx, y + 30.0, k, 24.0), ("sco", d), ["Copiar A en B", "Copiar B en A"][d], None, "Pone la misma canción en el mismo punto").clicked() { self.double(d); }
        }
        let y = a.bottom() - 26.0; let mut v = self.xf; if fader(ui, r(a.left(), y, a.width() - 74.0, 24.0), "sxf", &mut v, 0.5, false) { self.set_ctl("xfader", v); } let c = self.x.p.cut; if button(ui, r(a.right() - 66.0, y, 66.0, 24.0), "corte", "Corte", c.then_some(pal().hot), "El crossfader abre de golpe en los extremos, para hacer scratch").clicked() { self.x.p.cut = !c; self.send(Cmd::Cut(!c)); }
    }
    /// Copia el plato `from` en el otro, con la misma posición y velocidad.
    pub fn double(&mut self, from: usize) {
        let to = 1 - from; let n = ["A", "B"]; if self.decks[from].track.is_none() { self.status = format!("El plato {} está vacío", n[from]); return; } if self.playing(to) { self.status = format!("El plato {} está sonando: páusalo antes de copiar encima", n[to]); return; }
        let s = &self.decks[from]; let (track, len, wave, pcm, cue, range, lock, lp) = (s.track.clone(), s.n, s.wave.clone(), s._pcm.clone(), s.cue, s.range, s.keylock, s.lp); let (hits, seen) = (s.hits.clone(), s.seen); let pitch = self.pitch_now(from); let t = &mut self.decks[to]; t.ticket += 1; t.hits = hits; t.seen = seen; (t.loading, t.track, t.n, t.wave, t._pcm, t.cue, t.range, t.keylock, t.lp, t.pitch, t.sync, t.overview) = (false, track, len, wave, pcm, cue, range, lock, lp, pitch, false, None); self.send(Cmd::Double(from)); self.status = format!("Plato {} copiado en {}", n[from], n[to]);
    }
    fn mix_master(&mut self, ui: &mut Ui, a: Rect) {
        let gap = a.height() / 4.0; let line = |ui: &Ui, i: usize, s: &str| { let y = a.top() + gap * i as f32; if i > 0 { ui.painter().hline(a.x_range(), y - 5.0, Stroke::new(1.0, pal().line)); } text(ui, pos2(a.left(), y + 7.0), Align2::LEFT_CENTER, s, bold(10.0), pal().dim, 200.0); y + 20.0 }; let trial = self.x.p.trial.is_some();
        let y = line(ui, 0, if trial { "ENSAYO" } else { "SALIDA MASTER" }); let mut v = self.master; if knob(ui, pos2(a.left() + 24.0, y + 13.0), 13.0, "mm", "Volumen", &mut v, 0.85, pal().ink) { self.set_ctl("master", v); } meter(ui, r(a.left() + 62.0, y + 4.0, a.width() - 62.0, 10.0), self.sh.level.get()); text(ui, pos2(a.left() + 62.0, y + 26.0), Align2::LEFT_CENTER, if trial { "El medidor es el del público" } else { "Limitador siempre activo" }, font(10.0), pal().dim, a.width() - 62.0);
        let y = line(ui, 1, "AUDÍFONOS"); for (i, (s, id)) in [("Volumen", "cuevol"), ("Cue/Mix", "cuemix")].iter().enumerate() { let mut v = self.ctl(id).unwrap_or(0.0); if knob(ui, pos2(a.left() + 24.0 + i as f32 * 62.0, y + 13.0), 13.0, *id, s, &mut v, [0.7, 0.0][i], pal().ink) { self.set_ctl(id, v); } } if button(ui, r(a.right() - 118.0, y + 2.0, 118.0, 26.0), "msand", if trial { "Salir de Sandbox" } else { "Sandbox" }, trial.then_some(pal().hot), "Ensaya en los audífonos mientras el público sigue oyendo la mezcla").clicked() { self.sandbox(); }
        let y = line(ui, 2, "EFECTO EN EL MASTER"); let mut fx = self.x.p.mfx; let mut ch = false; let e = r(a.left(), y + 2.0, a.width() * 0.44, 24.0); let mut c = ui.new_child(egui::UiBuilder::new().max_rect(e)); egui::ComboBox::from_id_salt("mfx").width(e.width()).selected_text(fx.kind.name()).show_ui(&mut c, |ui| for (k, s) in FxKind::ALL { if ui.selectable_value(&mut fx.kind, k, s).clicked() { fx.on = fx.on && fx.kind == self.x.p.mfx.kind; ch = true; } });
        if button(ui, r(e.right() + 8.0, y + 2.0, a.right() - 46.0 - e.right(), 24.0), "mfo", if fx.on { "Quitar" } else { "Activar" }, fx.on.then_some(pal().hot), "Se aplica a todo lo que oye el público").clicked() { fx.on = !fx.on; ch = true; } ch |= knob(ui, pos2(a.right() - 16.0, y + 14.0), 12.0, "mfa", "", &mut fx.amt, 0.5, pal().hot); if ch { if trial { self.status = "Sal de Sandbox para cambiar el efecto del master".into(); } else { self.x.p.mfx = fx; self.send(Cmd::MasterFx(fx)); } }
        let y = line(ui, 3, "GRABACIÓN"); let s = self.rec.as_ref().map_or("Grabar".to_string(), |r| format!("Detener {}", clock(r.1.elapsed().as_secs_f64()))); if button_as(ui, r(a.left(), y + 2.0, 118.0, 26.0), "mrec", &s, if self.rec.is_some() { Look { fill: RED, strong: true, ..hollow() } } else { hollow() }, "Graba el master en WAV").clicked() { self.record(); } text(ui, pos2(a.left() + 128.0, y + 15.0), Align2::LEFT_CENTER, "En Música/404 Hz", font(10.0), pal().dim, a.width() - 128.0);
    }

    // ---- Sandbox ----
    pub fn sandbox(&mut self) {
        if self.x.p.trial.is_some() { self.sandbox_off(); self.status = "Sandbox cerrado: la mezcla sigue como estaba".into(); return; }
        let stop = if !self.routes.iter().any(|r| r.src == output::CUE) { "Para usar Sandbox, elige una salida de audífonos en Configuración, Audio" } else if self.x.auto.on || self.x.p.karaoke { "Detén Automix y Karaoke para abrir Sandbox" } else if self.mixing() || self.decks.iter().any(|d| d.loading || d.scratching || d.held_cue) { "Espera a que termine la mezcla o suelta el plato para abrir Sandbox" } else if self.decks.iter().all(|d| d.track.is_none()) { "Carga una pista para abrir Sandbox" } else { "" };
        if !stop.is_empty() { self.status = stop.into(); return; } self.x.p.trial = Some(Trial { decks: self.decks.clone(), xf: self.xf, master: self.master, padvol: self.padvol }); for d in &mut self.decks { d.pfl = false; } self.send(Cmd::Sandbox(true)); self.status = "Ensayas en los audífonos; el público no oye tus cambios".into();
    }
    /// Vuelve a la mezcla en vivo, que nunca se tocó.
    pub fn sandbox_off(&mut self) {
        let Some(t) = self.x.p.trial.take() else { return }; let last = [self.decks[0].ticket, self.decks[1].ticket]; self.decks = t.decks; for d in 0..2 { self.decks[d].ticket = last[d] + 1; self.decks[d].overview = None; self.sh.deck[d].playing.store(self.sh.live[d].playing.load(Relaxed), Relaxed); } (self.xf, self.master, self.padvol) = (t.xf, t.master, t.padvol); self.x.jog_end = [None; 2]; self.x.touched = [false; 2]; self.x.glide = [None; 2]; self.x.start = None; self.drop_fade(); self.send(Cmd::Sandbox(false)); self.send(Cmd::Cross(self.xf));
    }
    /// Mesita con lo que oye el público mientras se ensaya: la onda, dónde va en vivo y dónde va el ensayo.
    pub fn sandbox_deck(&mut self, ui: &mut Ui, q: Rect) {
        let Some(t) = &self.x.p.trial else { return }; let p = ui.painter().with_clip_rect(q.expand(1.0)); p.rect(q, 6.0, pal().panel, Stroke::new(1.5, pal().hot), StrokeKind::Inside);
        let has = |d: usize, on: bool| t.decks[d].track.is_some() && (!on || self.sh.live[d].playing.load(Relaxed)); let mut l: Vec<usize> = (0..2).filter(|d| has(*d, true)).collect(); if l.is_empty() { l = (0..2).filter(|d| has(*d, false)).take(1).collect(); }
        let a = Rect::from_min_max(q.min + vec2(5.0, 4.0), pos2(q.right() - 62.0, q.bottom() - 4.0)); let two = l.len() > 1; let h = if two { a.height() / 2.0 } else { a.height() };
        for (i, d) in l.into_iter().enumerate() {
            let k = &t.decks[d]; let row = r(a.left(), a.top() + i as f32 * h, a.width(), h - if two { 1.0 } else { 0.0 }); let live = self.sh.live[d].pos.get(); let name = k.track.as_ref().map_or("", |t| &t.title); let left = clock(((k.n - live) / self.sr).max(0.0));
            let b = r(row.left(), row.top(), 18.0, row.height()); p.rect_filled(b, 3.0, pal().col[d]); text(ui, b.center(), Align2::CENTER_CENTER, ["A", "B"][d], bold(11.0), pal().well, 18.0);
            let o = if two { Rect::from_min_max(pos2(b.right() + 96.0, row.top() + 1.0), row.max) } else { Rect::from_min_max(pos2(b.right() + 6.0, row.top() + 15.0), row.max) }; let y = if two { row.center().y } else { row.top() + 7.0 };
            text(ui, pos2(b.right() + 6.0, y), Align2::LEFT_CENTER, name, bold(10.5), pal().ink, if two { 86.0 } else { o.width() - 96.0 }); if !two { text(ui, pos2(o.right(), y), Align2::RIGHT_CENTER, &format!("En vivo −{left}"), mono(10.0), pal().hot, 92.0); }
            p.rect_filled(o, 2.0, pal().well); let at = |s: f64| o.left() + ((s / k.n.max(1.0)) as f32).clamp(0.0, 1.0) * o.width(); if let Some(w) = &k.wave { self.strip(&p, o, d, w); } p.rect_filled(Rect::from_min_max(o.min, pos2(at(live), o.bottom())), 0.0, pal().well.gamma_multiply(0.55));
            // El ensayo solo se marca si sigue en la misma canción.
            let mark = |x: f32, c: Color32, top: bool| { p.vline(x, o.y_range(), Stroke::new(5.0, pal().well)); p.vline(x, o.y_range(), Stroke::new(2.5, c)); let (y, s) = if top { (o.top(), 1.0) } else { (o.bottom(), -1.0) }; p.add(egui::Shape::convex_polygon(vec![pos2(x - 5.5, y), pos2(x + 5.5, y), pos2(x, y + 7.0 * s)], c, Stroke::NONE)); };
            if self.decks[d].track.as_ref().map(|t| &t.path) == k.track.as_ref().map(|t| &t.path) { mark(at(self.pos(d)), pal().hot, false); } mark(at(live), Color32::WHITE, true);
            ui.interact(o, id(("sandbox-onda", d)), Sense::hover()).on_hover_text(format!("{name}. Quedan {left}\nBlanco: lo que oye el público\nAmarillo: donde vas ensayando"));
        }
        if button(ui, r(q.right() - 57.0, q.top() + 6.0, 52.0, q.height() - 12.0), "sal", "Volver", Some(pal().hot), "Cierra el ensayo y vuelve a lo que está sonando, sin cortarlo").clicked() { self.sandbox(); }
    }
    /// Onda entera en pequeño. De una canción larga basta mirar unos puntos por columna.
    fn strip(&self, p: &egui::Painter, o: Rect, d: usize, w: &Arc<hz404_core::analysis::Wave>) {
        let top = super::wave::tops(w);
        let (m, cols) = (w.lo.len(), o.width() as usize); if m == 0 || w.mi.len() != m || w.hi.len() != m { return; } let tones = self.tones(d);
        for x in 0..cols { let (a, e) = (x * m / cols, ((x + 1) * m / cols).max(x * m / cols + 1).min(m)); let step = ((e - a) / 8).max(1); let mut v = [0.0f32; 3]; for i in (a..e).step_by(step) { for (z, b) in [&w.lo, &w.mi, &w.hi].into_iter().enumerate() { v[z] = v[z].max(b[i] as f32 / top[z]); } } let h = v[0].max(v[1]).max(v[2]).min(1.0) * o.height() * 0.48; let c = super::wave::blend(v, &tones, self.store.wave % 3); let x = o.left() + x as f32 + 0.5; p.vline(x, o.center().y - h..=o.center().y + h, Stroke::new(1.0, mix(pal().well, c, 0.6))); }
    }

    // ---- Panel lateral ----
    pub fn side_tabs(&mut self, ui: &mut Ui, q: Rect) {
        ui.painter().hline(q.x_range().shrink(1.0), q.top(), Stroke::new(1.0, pal().line)); let w = q.width() / 7.0;
        for (i, (s, tip)) in TABS.iter().zip(["Deja pistas listas para más tarde", "Otras versiones y lo que combina", "Bancos de sonidos", "Mezcla sola la cola", "Turnos de cantantes", "Una carpeta siempre a mano", "Pistas que ya se reprodujeron"]).enumerate() { let b = r(q.left() + i as f32 * w, q.top() + 1.0, w, q.height() - 2.0); let x = ui.interact(b, ui.scope_id().with(("lado", i)), Sense::click()).on_hover_text(tip); let on = self.x.side == i; if on || x.hovered() { ui.painter().rect_filled(b.shrink(2.0), 4.0, mix(pal().panel, pal().ink, if on { 0.16 } else { 0.07 })); } let live = i == 3 && self.x.auto.on || i == 4 && self.x.p.karaoke; let c = if live { pal().col[1] } else if on || x.hovered() { pal().ink } else { pal().dim }; icon(ui, i, b.center() - vec2(0.0, 7.0), c); text(ui, pos2(b.center().x, b.bottom() - 9.0), Align2::CENTER_CENTER, s, font(9.0), c, w); if [0, 2, 3, 4].contains(&i) { self.x.drops.zones.push((b, super::drop::Zone::Tab(i))); if egui::DragAndDrop::has_payload_of_type::<Track>(ui.ctx()) && ui.rect_contains_pointer(b) { self.x.side = i; } } if x.clicked() { self.x.side = i; } }
    }
    /// Fila compacta: se arrastra, se carga con doble clic y se manda a Automix con «+».
    fn mini(&mut self, ui: &mut Ui, i: usize, t: &Track) {
        let (b, x) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click_and_drag()); if x.hovered() || i % 2 == 1 { ui.painter().rect_filled(b, 0.0, mix(pal().panel, pal().ink, if x.hovered() { 0.08 } else { 0.03 })); } let w = b.width() - 46.0; let s = [t.artist.clone(), if t.bpm > 0.0 { format!("{:.0}", t.bpm) } else { String::new() }, t.key.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        let old = self.x.side != 6 && self.x.played.contains(&t.path); let n = text(ui, pos2(b.left() + 9.0, b.top() + 12.0), Align2::LEFT_CENTER, &t.title, font(11.5), if old { pal().dim } else { pal().ink }, w); if old { strike(ui, n, pal().ink); } text(ui, pos2(b.left() + 9.0, b.top() + 26.0), Align2::LEFT_CENTER, &s, font(9.5), pal().dim, w); if button_as(ui, r(b.right() - 31.0, b.top() + 7.0, 22.0, 22.0), ("mini", i, &t.path), "+", hollow(), "Enviar a Automix").clicked() { self.enqueue(vec![t.clone()]); }
        if x.clicked() { self.sel = Some(t.path.clone()); } if x.double_clicked() { let d = (0..2).find(|d| !self.playing(*d)).unwrap_or(1); self.load(d, t.clone()); } x.dnd_set_drag_payload(t.clone());
    }
    fn hint(ui: &Ui, q: Rect, a: &str, b: &str) { text(ui, pos2(q.center().x, q.top() + 70.0), Align2::CENTER_CENTER, a, font(11.5), pal().dim, q.width() - 16.0); text(ui, pos2(q.center().x, q.top() + 88.0), Align2::CENTER_CENTER, b, font(10.0), pal().dim, q.width() - 16.0); }
    pub fn side_played(&mut self, ui: &mut Ui, q: Rect) {
        let top = q.top() + 6.0; let l = q.left() + 10.0; let w = q.width() - 20.0;
        let count = self.x.played.len();
        text(ui, pos2(l, top + 12.0), Align2::LEFT_CENTER, &format!("Reproducidas ({count})"), bold(11.5), pal().ink, w - 76.0);
        if count > 0 && button(ui, r(q.right() - 74.0, top, 64.0, 24.0), "played-cl", "Limpiar", None, "").clicked() { self.x.played.clear(); }
        let body = Rect::from_min_max(pos2(q.left(), top + 30.0), q.max);
        let list: Vec<Track> = self.x.played.iter().filter_map(|p| self.known(p)).collect();
        if list.is_empty() { Self::hint(ui, body, "Aún no ha sonado ninguna pista", "Las que cargues en un plato aparecerán aquí"); return; }
        let mut s = ui.new_child(egui::UiBuilder::new().max_rect(body));
        egui::ScrollArea::vertical().id_salt("sonaron").auto_shrink(false).show(&mut s, |ui| {
            for (i, t) in list.iter().enumerate() { self.mini(ui, i, t); }
        });
    }
    pub fn side_remixes(&mut self, ui: &mut Ui, q: Rect) {
        let Some(t) = self.sel.clone().and_then(|p| self.known(&p)).or(self.decks[self.active].track.clone()) else { Self::hint(ui, q, "Elige una canción", "Aquí verás sus otras versiones"); return }; let key = (t.path.clone(), self.x.rev);
        if self.x.p.like.as_ref().is_none_or(|l| l.0 != key) { let s = stem(&t.title); let near = |a: &str| !s.is_empty() && (a == s || s.len() > 4 && a.starts_with(&format!("{s} ")) || a.len() > 4 && s.starts_with(&format!("{a} "))); let all: Vec<&Track> = self.store.tracks.values().chain(self.files.iter().filter(|f| !self.store.tracks.contains_key(&f.path))).filter(|x| x.path != t.path && !x.bad).collect(); let mut v: Vec<Track> = all.iter().filter(|x| near(&stem(&x.title))).map(|x| (*x).clone()).collect(); v.sort_by_key(|x| x.title.to_lowercase()); let n = v.len(); let mut c: Vec<Track> = all.iter().filter(|x| t.bpm > 0.0 && x.bpm > 0.0 && !near(&stem(&x.title)) && library::tempo_gap(x.bpm, t.bpm) < 0.06 && library::keys_match(&x.key, &t.key)).map(|x| (*x).clone()).collect(); c.sort_by(|a, b| library::tempo_gap(a.bpm, t.bpm).total_cmp(&library::tempo_gap(b.bpm, t.bpm))); c.truncate(60); v.extend(c); self.x.p.like = Some((key, v, n)); }
        let (list, n) = self.x.p.like.as_ref().map(|l| (l.1.clone(), l.2)).unwrap(); text(ui, pos2(q.left() + 10.0, q.top() + 17.0), Align2::LEFT_CENTER, &t.title, bold(11.5), pal().ink, q.width() - 20.0); let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(q.left() + 1.0, q.top() + 32.0), q.max - vec2(1.0, 2.0)))); c.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt("remixes").auto_shrink(false).show(&mut c, |ui| { let sub = |ui: &mut Ui, s: &str| { let (b, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover()); text(ui, pos2(b.left() + 9.0, b.center().y), Align2::LEFT_CENTER, s, font(10.0), pal().dim, b.width() - 12.0); }; sub(ui, if n > 0 { "Otras versiones en tu música" } else { "Sin otras versiones en tu música" }); for (i, t) in list.iter().enumerate() { if i == n { sub(ui, "Combinan en tempo y tono"); } self.mini(ui, i, t); } });
    }
    pub fn side_clone(&mut self, ui: &mut Ui, q: Rect) {
        let have = self.x.p.clone.is_some(); if button(ui, r(q.left() + 10.0, q.top() + 8.0, q.width() - 20.0 - if have { 70.0 } else { 0.0 }, 24.0), "clonar", "Clonar la carpeta abierta", None, "La deja aquí mientras navegas por otras").clicked() { let n = match &self.folder { Folder::All => "Toda la música".into(), Folder::Recent => "Recién añadidas".into(), Folder::Match => "Va con lo que suena".into(), Folder::Smart(l) | Folder::List(l) => l.clone(), Folder::Dir(p) => p.file_name().map_or("Equipo".into(), |n| n.to_string_lossy().into_owned()) }; self.x.p.clone = Some((n, self.visible().to_vec())); }
        if have && button(ui, r(q.right() - 74.0, q.top() + 8.0, 64.0, 24.0), "declonar", "Quitar", None, "").clicked() { self.x.p.clone = None; } let Some((n, l)) = self.x.p.clone.take() else { Self::hint(ui, q, "Nada clonado", "Abre una carpeta y pulsa el botón"); return }; text(ui, pos2(q.left() + 10.0, q.top() + 46.0), Align2::LEFT_CENTER, &format!("{n}: {} pistas", l.len()), bold(11.0), pal().ink, q.width() - 20.0);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(q.left() + 1.0, q.top() + 60.0), q.max - vec2(1.0, 2.0)))); c.spacing_mut().item_spacing.y = 0.0; egui::ScrollArea::vertical().id_salt("clon").auto_shrink(false).show_rows(&mut c, 36.0, l.len(), |ui, range| for i in range { let t = self.known(&l[i].path).unwrap_or(l[i].clone()); self.mini(ui, i, &t); }); if self.x.p.clone.is_none() { self.x.p.clone = Some((n, l)); }
    }
    /// Apunta una canción con el nombre escrito; sin nombre, con un número que se cambia después.
    pub fn sing_add(&mut self, t: Track) {
        let mut name = std::mem::take(&mut self.x.p.name).trim().to_string(); if name.is_empty() { name = (self.store.karaoke.len() + 1..).map(|n| format!("Cantante {n}")).find(|n| !self.store.karaoke.iter().any(|s| s.name == *n)).unwrap(); }
        self.status = format!("{name} canta {}", t.title); self.store.tracks.entry(t.path.clone()).or_insert(t.clone()); self.store.karaoke.push(Singer { name, path: t.path, sung: false }); self.touch();
    }
    pub fn side_karaoke(&mut self, ui: &mut Ui, q: Rect) {
        self.karaoke_drop(ui, q); let on = self.x.p.karaoke; let (l, w) = (q.left() + 10.0, q.width() - 20.0); if button_as(ui, r(l, q.top() + 8.0, w, 24.0), "kon", if on { "Detener karaoke" } else { "Iniciar karaoke" }, if on { Look { fill: pal().col[1], ink: pal().well, strong: true, ..flat() } } else { Look { strong: true, edge: pal().line, ..flat() } }, "Entre cantantes suena de fondo la cola de Automix").clicked() { self.karaoke(!on); }
        let e = ui.put(r(l, q.top() + 38.0, w - 78.0, 26.0), TextEdit::singleline(&mut self.x.p.name).id(id("cantante")).hint_text("Quién canta").char_limit(40).align(Align2::LEFT_CENTER)); let enter = e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if button(ui, r(l + w - 72.0, q.top() + 38.0, 72.0, 26.0), "kadd", "Añadir", None, "Con la canción elegida en la biblioteca").clicked() || enter { match self.sel.clone().and_then(|p| self.known(&p)) { _ if self.x.p.name.trim().is_empty() => self.status = "Escribe quién canta".into(), None => self.status = "Elige antes su canción en la biblioteca".into(), Some(t) => self.sing_add(t) } }
        let list = self.store.karaoke.clone(); if list.is_empty() { Self::hint(ui, q.translate(vec2(0.0, 24.0)), "Nadie en la lista", "Arrastra una canción aquí"); return; } let mut out = list.clone(); let (mut sing, mut gone) = (None, None); let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(q.left() + 1.0, q.top() + 72.0), q.max - vec2(1.0, 2.0)))); c.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt("karaoke").auto_shrink(false).show(&mut c, |ui| { let next = list.iter().position(|s| !s.sung); for (i, s) in list.iter().enumerate() { let (b, x) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click()); x.on_hover_text("Clic derecho: cambiar el nombre").context_menu(|ui| { let e = ui.add(TextEdit::singleline(&mut out[i].name).char_limit(40).desired_width(170.0)); if ui.input(|i| i.key_pressed(Key::Enter)) { ui.close(); } else if !e.has_focus() { e.request_focus(); } }); if next == Some(i) { ui.painter().rect_filled(r(b.left(), b.top(), 3.0, b.height()), 0.0, pal().hot); } let ink = if s.sung { pal().dim } else { pal().ink }; text(ui, pos2(b.left() + 9.0, b.top() + 12.0), Align2::LEFT_CENTER, &format!("{}. {}", i + 1, s.name), bold(11.5), ink, b.width() - 118.0); let t = self.known(&s.path).map_or("Ya no está".into(), |t| t.title); text(ui, pos2(b.left() + 9.0, b.top() + 27.0), Align2::LEFT_CENTER, &if s.sung { format!("Ya cantó · {t}") } else { t }, font(9.5), pal().dim, b.width() - 118.0);
            if button(ui, r(b.right() - 104.0, b.top() + 8.0, 50.0, 22.0), ("kc", i), "Cantar", (next == Some(i)).then_some(pal().hot), "Pone su canción").clicked() { sing = Some(i); } if i > 0 { let z = r(b.right() - 50.0, b.top() + 8.0, 20.0, 22.0); if button_as(ui, z, ("ku", i), "", hollow(), "Subir").clicked() { out.swap(i - 1, i); } tri(ui, z.center(), 3.5, 2, pal().ink); } if button_as(ui, r(b.right() - 27.0, b.top() + 8.0, 20.0, 22.0), ("kx", i), "×", hollow(), "Quitar").clicked() { gone = Some(i); } } });
        if let Some(i) = gone { out.remove(i); }
        if out.len() != list.len() || out.iter().zip(&list).any(|(a, b)| a.path != b.path || a.name != b.name) { self.store.karaoke = out; self.touch(); } else if let Some(i) = sing { self.sing(i); }
    }
    pub fn karaoke(&mut self, on: bool) { if on && self.x.p.trial.is_some() { self.status = "Sal de Sandbox para iniciar el karaoke".into(); return; } self.x.p.karaoke = on; self.x.p.go = on; if on { self.automix(false); self.status = if self.store.queue.is_empty() { "Karaoke en marcha. Añade pistas a Automix para tener música de fondo".into() } else { "Karaoke en marcha".into() }; } }
    fn sing(&mut self, i: usize) {
        if self.x.p.trial.is_some() { self.status = "Sal de Sandbox para poner al cantante".into(); return; } let Some(d) = (0..2).find(|d| !self.playing(*d)) else { self.status = "Los dos platos están sonando: pausa uno".into(); return }; let s = self.store.karaoke[i].clone(); let Some(t) = self.known(&s.path) else { self.status = format!("La canción de {} ya no está", s.name); return };
        self.automix(false); self.store.karaoke[i].sung = true; self.touch(); self.x.start = Some((d, t.path.clone())); self.load(d, t); self.x.p.go = false; self.status = format!("Canta {}", s.name);
    }
    /// Música de fondo cuando una canción termina sola.
    pub fn karaoke_tick(&mut self) {
        if let Some(d) = (0..2).find(|d| self.playing(*d)) { self.x.p.last = d; } if !self.x.p.karaoke || self.x.start.is_some() || self.playing(0) || self.playing(1) || self.decks.iter().any(|d| d.loading || d.scratching) { return; }
        let l = self.x.p.last; if !self.x.p.go && !(self.decks[l].n > 0.0 && self.pos(l) > self.decks[l].n - 0.1 * self.sr) { return; } self.x.p.go = false; if self.store.queue.is_empty() { return; } let p = self.store.queue.remove(0); self.store.queue.push(p.clone()); if let Some(t) = self.known(&p) { let d = if self.decks[l].n > 0.0 { 1 - l } else { l }; self.x.start = Some((d, p)); self.load(d, t); self.status = "Música de fondo hasta el próximo cantante".into(); }
    }
    pub fn banks(&mut self, by: isize) { let l: Vec<usize> = crate::dsp::BLOCKS.iter().copied().chain(self.own_banks()).collect(); let i = l.iter().position(|b| *b == self.bank()).unwrap_or(0) as isize; self.bank_go(l[(i + by).rem_euclid(l.len() as isize) as usize]); }
}
#[cfg(test)]
mod tests { use super::*; #[test] fn versions_share_a_stem() { for (a, b) in [("Tu Es Foutu (Tujamo Remix)", "Tu es foutu"), ("Oh No [Extended Mix]", "Oh, no - Radio Edit"), ("Mi Gente feat. Alguien", "Mi gente")] { assert_eq!(stem(a), stem(b)); } assert_ne!(stem("Bailando"), stem("Bailando sola")); } }
