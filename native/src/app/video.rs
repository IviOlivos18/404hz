//! Pestaña VÍDEO del mezclador y ventana de salida para el proyector o la segunda pantalla.
use super::*;
use crate::{film::{self, Clip, Setup}, screen::{self, Gpu, Mood, Side, Steps, TRANSITIONS, VISUALS}};

/// Efecto de vídeo que acompaña a cada efecto de sonido.
fn twin(k: FxKind) -> &'static str { match k { FxKind::Echo => "Estela", FxKind::Reverb => "Oleaje", FxKind::Flanger => "Color partido", FxKind::Gate => "Destello", FxKind::Phaser => "Giro de color", FxKind::Dist => "Señal rota", FxKind::Robot => "Mosaico" } }
pub struct Video { gpu: Option<Result<Gpu, String>>, clips: [Option<(PathBuf, Clip)>; 2], pub out: Arc<std::sync::atomic::AtomicBool>, visual: [usize; 2], pub fx: [(Option<String>, f32); 3], /// Efecto recibido de un archivo, a la espera de probarlo en la tarjeta gráfica.
    pub check: Option<(String, String)>, alone: bool, x: f32, k: f32, go: Option<(Instant, f32, f32)>, tick: Instant, born: Instant, setup: Option<Setup>, ready: Option<bool>, drawn: bool }
impl Default for Video { fn default() -> Self { Self { gpu: None, clips: [None, None], out: Default::default(), visual: [0, 1], fx: [(None, 0.6), (None, 0.6), (None, 0.6)], check: None, alone: false, x: 0.5, k: 0.5, go: None, tick: Instant::now(), born: Instant::now(), setup: None, ready: None, drawn: false } } }
fn window() -> egui::ViewportId { egui::ViewportId::from_hash_of("hz404-salida") }
fn upright() -> Rect { Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)) }

impl App {
    /// Vídeo de la pista de un plato: el que se eligió para ella o el suyo propio.
    fn clip_path(&self, d: usize) -> Option<(PathBuf, bool)> { let t = self.decks[d].track.as_ref()?; if let Some(p) = self.store.clips.get(&t.path) { return Some((p.clone(), true)); } library::is_video(&t.path).then(|| (t.path.clone(), false)) }
    /// Se llama en cada cuadro, antes de dibujar. Sin nadie mirando, no gasta nada.
    pub fn video_tick(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(r) = self.x.v.setup.as_ref().and_then(|s| s.result()) { self.x.v.setup = None; match r { Ok(()) => { self.x.v.ready = Some(true); self.status = "Complemento de vídeo instalado".into(); for t in self.files.iter_mut().chain(self.store.tracks.values_mut()) { if t.bad && library::is_extra(&t.path) { t.bad = false; } } self.x.rev += 1; self.measure(); } Err(e) => self.status = e } }
        if let Some((n, body)) = self.x.v.check.take() { let g = self.x.v.gpu.get_or_insert_with(|| Gpu::new(frame)); let r = match g { Ok(g) => g.test(&body), Err(e) => Err(e.clone()) }; match r { Ok(()) => { self.add_fx(library::OwnFx { name: n, glsl: body, ..Default::default() }); } Err(e) => { eprintln!("efecto {n}: {e}"); self.status = format!("«{n}» no es un efecto válido: {}", e.lines().next().unwrap_or("")); } } }
        let out = self.x.v.out.load(Relaxed); if !out && self.x.p.mix != 1 { self.x.v.clips = [None, None]; self.x.v.drawn = false; return; }
        if self.x.v.ready.is_none() { self.x.v.ready = Some(film::works(&film::ffmpeg())); } if self.x.v.gpu.is_none() { let g = Gpu::new(frame); if let Err(e) = &g { eprintln!("vídeo: {e}"); } self.x.v.gpu = Some(g); }
        let now = Instant::now(); let dt = (now - self.x.v.tick).as_secs_f32().min(0.1); self.x.v.tick = now;
        for d in 0..2 {
            let at = self.pos(d) / self.sr; let want = self.clip_path(d).filter(|_| self.x.v.ready == Some(true)); if self.x.v.clips[d].as_ref().map(|c| &c.0) != want.as_ref().map(|w| &w.0) { let c = ctx.clone(); self.x.v.clips[d] = want.map(|(p, looped)| (p.clone(), Clip::open(p, at, looped, move || c.request_repaint()))); }
            if let Some((_, c)) = &self.x.v.clips[d] { c.seek(at); }
        }
        if let Some((t, a, b)) = self.x.v.go { let q = (t.elapsed().as_secs_f32() / 2.0).min(1.0); self.x.v.x = a + (b - a) * q; if q >= 1.0 { self.x.v.go = None; } }
        // Unido al audio: sigue al crossfader y, si solo suena un plato, enseña ese.
        let goal = if self.x.v.alone { self.x.v.x } else { match (self.decks[0].track.is_some(), self.decks[1].track.is_some()) { (true, false) => 0.0, (false, true) => 1.0, _ => match (self.playing(0), self.playing(1)) { (true, false) => 0.0, (false, true) => 1.0, _ => self.xf } } };
        let step = dt * 2.5; let gap = goal - self.x.v.k; self.x.v.k = if self.x.v.alone || gap.abs() <= step { goal } else { self.x.v.k + step.copysign(gap) };
        let time = self.x.v.born.elapsed().as_secs_f32() % 3600.0;
        let sides = [0, 1].map(|d| { let c = pal().col[d]; let beat = if self.decks[d].track.is_some() { ((self.pos(d) - self.first(d)) / self.beat(d)).rem_euclid(1.0) as f32 } else { 1.0 }; let fx = if self.store.no_twin { vec![] } else { (0..3).map(|i| self.slot(d, i)).filter(|f| f.on).take(1).flat_map(|f| self.steps(twin(f.kind), f.amt)).collect() };
            Side { film: self.x.v.clips[d].as_ref().and_then(|c| c.1.picture()), visual: self.x.v.visual[d], fx, mood: Mood { time, beat, level: self.sh.deck[d].level.get().clamp(0.0, 1.0) as f32, tint: [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0) } } });
        let fx: Steps = self.x.v.fx.iter().filter_map(|f| f.0.as_ref().map(|e| self.steps(e, f.1))).flatten().collect(); let (trans, k) = (self.store.vtrans as usize, self.x.v.k); let mut fail = None; if let Some(Ok(g)) = &mut self.x.v.gpu { if let Err(e) = g.render(sides, trans, k, &fx) { eprintln!("vídeo: {e}"); fail = Some(e); } } self.x.v.drawn = fail.is_none(); if let Some(e) = fail { self.x.v.gpu = Some(Err(e)); }
        if out { self.video_window(ctx); } ctx.request_repaint_after(Duration::from_millis(if out || (0..2).any(|d| self.playing(d)) { 16 } else { 33 }));
    }
    /// Pasos de un efecto por su nombre: de la app, combinado o de un archivo.
    fn steps(&self, name: &str, amt: f32) -> Steps {
        let bad = |n: &str| matches!(&self.x.v.gpu, Some(Ok(g)) if g.bad.iter().any(|b| b == n)); let own = |n: &str| screen::effect(n).filter(|_| !bad(n));
        if let Some(b) = own(name) { return vec![(b.into(), amt)]; } let Some(o) = self.store.own_fx.iter().find(|o| !o.sound && o.name == name) else { return vec![] };
        if !o.glsl.is_empty() { return vec![(o.glsl.as_str().into(), amt)]; } o.video.iter().filter_map(|(n, a)| { let b = own(n).or_else(|| self.store.own_fx.iter().find(|o| o.name == *n && !o.glsl.is_empty()).map(|o| o.glsl.as_str()))?; Some((b.into(), (a * amt / 0.6).clamp(0.0, 1.0))) }).collect()
    }
    /// Nombres que salen en las listas: los de siempre, los instalados y los propios.
    pub fn video_effects(&self) -> Vec<String> { let got = |n: &str| self.store.got.contains(&format!("vfx.{n}")); screen::EFFECTS.iter().enumerate().filter(|(i, e)| *i < screen::BASE || got(e.0)).map(|(_, e)| e.0).chain(screen::MORE.iter().map(|m| m.0).filter(|n| got(n))).map(String::from).chain(self.store.own_fx.iter().filter(|o| !o.sound).map(|o| o.name.clone())).collect() }
    fn video_window(&self, ctx: &egui::Context) {
        let Some(Ok(g)) = &self.x.v.gpu else { return }; let (tex, open) = (g.ids[2], self.x.v.out.clone());
        ctx.show_viewport_deferred(window(), egui::ViewportBuilder::default().with_title("404 Hz · Salida de vídeo").with_app_id("404hz-nativa").with_inner_size([960.0, 540.0]).with_min_inner_size([320.0, 180.0]), move |ui, _| {
            let a = ui.ctx().content_rect(); ui.painter().rect_filled(a, 0.0, Color32::BLACK); let s = (a.width() / 16.0).min(a.height() / 9.0); let q = Rect::from_center_size(a.center(), vec2(16.0, 9.0) * s); ui.painter().image(tex, q, upright(), Color32::WHITE);
            let x = ui.interact(a, egui::Id::unique("salida"), Sense::click()); let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false)); let still = ui.input(|i| i.pointer.time_since_last_movement()) > 2.0;
            if x.double_clicked() || full && ui.input(|i| i.key_pressed(Key::Escape)) { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full)); }
            if x.hovered() && !still { let b = Rect::from_center_size(pos2(a.center().x, a.bottom() - 30.0), vec2(330.0, 28.0)); ui.painter().rect_filled(b, 6.0, Color32::from_black_alpha(190)); text(ui, b.center(), Align2::CENTER_CENTER, if full { "Doble clic para salir de pantalla completa" } else { "Doble clic para pantalla completa" }, font(12.0), Color32::WHITE, 320.0); } else if full && still { ui.ctx().set_cursor_icon(egui::CursorIcon::None); }
            if ui.input(|i| i.viewport().close_requested()) { open.store(false, Relaxed); }
        });
        ctx.request_repaint_of(window());
    }
    pub fn clip_chosen(&mut self, song: PathBuf, clip: PathBuf) { self.store.clips.insert(song, clip); self.touch(); }

    pub fn mix_video(&mut self, ui: &mut Ui, a: Rect) {
        let ids = match &self.x.v.gpu { Some(Ok(g)) if self.x.v.drawn => g.ids, Some(Err(e)) => { text(ui, a.center(), Align2::CENTER_CENTER, &format!("Sin vídeo: {e}"), font(11.5), pal().ink, a.width()); return; } _ => return }; let g = 6.0;
        // Monitores: A, salida y B.
        let side = a.width() * 0.25; let mid = a.width() - (side + g) * 2.0; let tall = mid * 9.0 / 16.0; let big = r(a.left() + side + g, a.top(), mid, tall); let view = |ui: &Ui, q: Rect, t, edge| { ui.painter().image(t, q, upright(), Color32::WHITE); ui.painter().rect_stroke(q, 2.0, Stroke::new(1.0, edge), StrokeKind::Outside); }; view(ui, big, ids[2], pal().line);
        for d in 0..2 {
            let q = r(if d == 0 { a.left() } else { a.right() - side }, a.top(), side, side * 9.0 / 16.0); view(ui, q, ids[d], pal().col[d]); let own = self.x.v.clips[d].as_ref().is_some_and(|c| !c.1.blind()); let x = ui.interact(q, ui.scope_id().with(("monitor", d)), Sense::click()); if !own { let v = self.x.v.visual[d]; if x.on_hover_text(format!("{}. Pulsa para cambiar el visual", VISUALS[v].0)).clicked() { self.x.v.visual[d] = (v + 1) % VISUALS.len(); } }
            let song = self.decks[d].track.as_ref().map(|t| t.path.clone()); let set = song.as_ref().is_some_and(|p| self.store.clips.contains_key(p)); let b = r(q.left(), a.top() + tall - 22.0, side, 22.0);
            if button_as(ui, b, ("clip", d), if set { "Quitar" } else { "Elegir…" }, Look { font: 10.5, ..hollow() }, if set { "Quita el vídeo elegido para esta canción" } else { "Pone un vídeo a la canción de este plato" }).clicked() { match song { None => self.status = format!("Carga primero una canción en el plato {}", ["A", "B"][d]), Some(p) if set => { self.store.clips.remove(&p); self.touch(); } Some(p) => { let c = ui.ctx().clone(); self.pick(Pick::Clip(p), &c); } } }
        }
        let mut y = big.bottom() + 8.0;
        // Transición y crossfader de vídeo.
        let w = a.width() * 0.4; let mut t = self.store.vtrans as usize % TRANSITIONS.len(); let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r(a.left(), y, w, 24.0))); egui::ComboBox::from_id_salt("vtrans").width(w).selected_text(TRANSITIONS[t].0).show_ui(&mut c, |ui| for (i, n) in TRANSITIONS.iter().enumerate() { ui.selectable_value(&mut t, i, n.0); }); if t != self.store.vtrans as usize { self.store.vtrans = t as u8; self.touch(); }
        let bw = (a.width() - w - g * 2.0) / 2.0; if button(ui, r(a.left() + w + g, y, bw, 24.0), "vgo", "Pasar", self.x.v.go.is_some().then_some(pal().hot), "Pasa el vídeo al otro plato en 2 segundos").clicked() { let v = &mut self.x.v; if !v.alone { v.alone = true; v.x = v.k; } v.go = Some((Instant::now(), v.x, if v.x > 0.5 { 0.0 } else { 1.0 })); }
        let link = !self.x.v.alone; if button(ui, r(a.right() - bw, y, bw, 24.0), "vlink", "Unido", link.then_some(pal().hot), "El vídeo sigue al crossfader de la música").clicked() { let v = &mut self.x.v; v.alone = link; v.x = v.k; v.go = None; } y += 30.0;
        let mut k = self.x.v.k; if fader(ui, r(a.left(), y, a.width(), 20.0), "vxf", &mut k, 0.5, false) { let v = &mut self.x.v; (v.alone, v.x, v.k, v.go) = (true, k, k, None); } y += 27.0;
        // Sin ffmpeg no hay vídeo de archivos: se instala desde aquí.
        if self.x.v.ready == Some(false) {
            let s = self.x.v.setup.as_ref().map(|s| s.part.load(Relaxed)); text(ui, pos2(a.center().x, y + 12.0), Align2::CENTER_CENTER, "Falta un complemento para ver vídeos,", font(11.0), pal().ink, a.width()); text(ui, pos2(a.center().x, y + 27.0), Align2::CENTER_CENTER, "y para abrir WMV, WMA y WEBM", font(11.0), pal().ink, a.width());
            let l = s.map_or("Instalar (30 MB)".into(), |p| format!("Descargando {p} %")); if button(ui, r(a.left() + 30.0, y + 40.0, a.width() - 60.0, 28.0), "vsetup", &l, Some(pal().hot), "Lo descarga y lo instala solo para 404 Hz").clicked() && s.is_none() { let c = ui.ctx().clone(); self.x.v.setup = Some(Setup::start(move || c.request_repaint())); }
        } else {
            let n = (((a.bottom() - 32.0 - y) / 28.0) as usize).clamp(1, 3);
            let all = self.video_effects(); for i in 0..n { let (mut e, mut amt) = self.x.v.fx[i].clone(); let w = a.width() * 0.52; let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r(a.left(), y, w, 24.0))); egui::ComboBox::from_id_salt(("vfx", i)).width(w).height(320.0).selected_text(e.clone().unwrap_or("Sin efecto".into())).show_ui(&mut c, |ui| { ui.selectable_value(&mut e, None, "Sin efecto"); for n in &all { ui.selectable_value(&mut e, Some(n.clone()), n); } ui.separator(); if ui.button("Añadir más…").clicked() { self.settings = true; self.x.tab = 9; } }); fader(ui, r(a.left() + w + g, y + 2.0, a.width() - w - g, 20.0), ("vamt", i), &mut amt, 0.6, false); self.x.v.fx[i] = (e, amt); y += 28.0; }
        }
        let y = a.bottom() - 26.0; let h = (a.width() - g) / 2.0; let twin = !self.store.no_twin; if button(ui, r(a.left(), y, h, 26.0), "vtwin", "Efectos unidos", twin.then_some(pal().hot), "Cada efecto de sonido pone su efecto en el vídeo de ese plato").clicked() { self.store.no_twin = twin; self.touch(); }
        let on = self.x.v.out.load(Relaxed); if button(ui, r(a.right() - h, y, h, 26.0), "vout", if on { "Cerrar salida" } else { "Abrir salida" }, on.then_some(pal().col[1]), "Ventana para el proyector o la segunda pantalla").clicked() { self.x.v.out.store(!on, Relaxed); }
    }
    pub fn video_debug(&self) -> serde_json::Value { let v = &self.x.v; let frame: Vec<_> = v.clips.iter().map(|c| c.as_ref().and_then(|c| c.1.picture()).map(|p| p.0)).collect(); let fx: Vec<_> = v.fx.iter().map(|f| f.0.clone()).collect(); serde_json::json!({ "drawn": v.drawn, "warm": v.gpu.as_ref().and_then(|g| g.as_ref().ok()).map(|g| (g.warmed(), g.bad.len())), "gpu": v.gpu.as_ref().map(|g| g.is_ok()), "k": v.k, "out": v.out.load(Relaxed), "ready": v.ready, "frame": frame, "fx": fx, "part": v.setup.as_ref().map(|s| s.part.load(Relaxed)) }) }
}
