//! Pestaña VÍDEO del mezclador y ventana de salida para el proyector o la segunda pantalla.
use super::*;
use crate::{film::{self, Clip, Setup}, screen::{self, Gpu, Mood, SHOW, Side, Steps, TRANSITIONS, VISUALS}};

/// Efecto de vídeo que acompaña a cada efecto de sonido.
fn twin(k: FxKind) -> &'static str { match k { FxKind::Echo => "Estela", FxKind::Reverb => "Oleaje", FxKind::Flanger => "Color partido", FxKind::Gate => "Destello", FxKind::Phaser => "Giro de color", FxKind::Dist => "Señal rota", FxKind::Robot => "Mosaico" } }
pub struct Video { gpu: Option<Result<Gpu, String>>, clips: [Option<(PathBuf, Clip)>; 2], pub out: Arc<std::sync::atomic::AtomicBool>, /// Platos con la imagen quitada a mano.
    hide: [bool; 2], /// Lo que se está oyendo, su volumen y el color entre los dos platos.
    ear: screen::Ear, loud: f32, hue: f32, /// Efecto recibido de un archivo, a la espera de probarlo en la tarjeta gráfica.
    pub check: Option<(String, String)>, /// Efecto que se está probando en la Tienda.
    pub peek: Option<&'static str>, alone: bool, x: f32, k: f32, go: Option<(Instant, f32, f32)>, tick: Instant, born: Instant, setup: Option<Setup>, ready: Option<bool>, drawn: bool }
impl Default for Video { fn default() -> Self { Self { gpu: None, clips: [None, None], out: Default::default(), hide: [false; 2], ear: Default::default(), loud: 0.0, hue: 0.0, check: None, peek: None, alone: false, x: 0.5, k: 0.5, go: None, tick: Instant::now(), born: Instant::now(), setup: None, ready: None, drawn: false } } }
fn window() -> egui::ViewportId { egui::ViewportId::from_hash_of("hz404-salida") }
fn upright() -> Rect { Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)) }

impl App {
    /// Vídeo de la pista de un plato: el que se eligió para ella o el suyo propio.
    fn clip_path(&self, d: usize) -> Option<(PathBuf, bool)> { let t = self.decks[d].track.as_ref()?; if let Some(p) = self.store.clips.get(&t.path) { return Some((p.clone(), true)); } library::is_video(&t.path).then(|| (t.path.clone(), false)) }
    /// Se llama en cada cuadro, antes de dibujar. Sin nadie mirando, no gasta nada.
    pub fn video_tick(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(r) = self.x.v.setup.as_ref().and_then(|s| s.result()) { self.x.v.setup = None; match r { Ok(()) => { self.x.v.ready = Some(true); self.status = "Complemento de vídeo instalado".into(); for t in self.files.iter_mut().chain(self.store.tracks.values_mut()) { if t.bad && library::is_extra(&t.path) { t.bad = false; } } self.x.rev += 1; self.x.want = Default::default(); } Err(e) => self.status = e } }
        if let Some((n, body)) = self.x.v.check.take() { let g = self.x.v.gpu.get_or_insert_with(|| Gpu::new(frame)); let r = match g { Ok(g) => g.test(&body), Err(e) => Err(e.clone()) }; match r { Ok(()) => { self.add_fx(library::OwnFx { name: n, glsl: body, ..Default::default() }); } Err(e) => { eprintln!("efecto {n}: {e}"); self.status = format!("«{n}» no es un efecto válido: {}", e.lines().next().unwrap_or("")); } } }
        if self.settings && self.x.tab == 5 { self.shop_tick(ctx, frame); } else { self.x.v.peek = None; }
        let out = self.x.v.out.load(Relaxed); if !out && self.x.p.mix != 1 && !(self.settings && self.x.tab == 9) { self.x.v.clips = [None, None]; self.x.v.drawn = false; return; }
        if self.x.v.ready.is_none() { self.x.v.ready = Some(film::works(&film::ffmpeg())); } if self.x.v.gpu.is_none() { let g = Gpu::new(frame); if let Err(e) = &g { eprintln!("vídeo: {e}"); } self.x.v.gpu = Some(g); } if let (true, Some(Err(e))) = (out, &self.x.v.gpu) { self.status = format!("No se puede abrir el vídeo: {e}"); self.x.v.out.store(false, Relaxed); return; }
        let now = Instant::now(); let dt = (now - self.x.v.tick).as_secs_f32().min(0.1); self.x.v.tick = now;
        for d in 0..2 {
            let at = self.pos(d) / self.sr; let want = self.clip_path(d).filter(|_| self.x.v.ready == Some(true) && !self.x.v.hide[d]); if self.x.v.clips[d].as_ref().map(|c| &c.0) != want.as_ref().map(|w| &w.0) { let c = ctx.clone(); self.x.v.clips[d] = want.map(|(p, looped)| (p.clone(), Clip::open(p, at, looped, move || c.request_repaint()))); }
            if let Some((_, c)) = &self.x.v.clips[d] { c.seek(at); }
        }
        if let Some((t, a, b)) = self.x.v.go { let q = (t.elapsed().as_secs_f32() / 2.0).min(1.0); self.x.v.x = a + (b - a) * q; if q >= 1.0 { self.x.v.go = None; } }
        // Unido al audio: sigue al crossfader y, si solo suena un plato, enseña ese.
        let goal = if self.x.v.alone { self.x.v.x } else { match (self.decks[0].track.is_some(), self.decks[1].track.is_some()) { (true, false) => 0.0, (false, true) => 1.0, _ => match (self.playing(0), self.playing(1)) { (true, false) => 0.0, (false, true) => 1.0, _ => self.xf } } };
        let step = dt * 2.5; let gap = goal - self.x.v.k; self.x.v.k = if self.x.v.alone || gap.abs() <= step { goal } else { self.x.v.k + step.copysign(gap) };
        let time = self.x.v.born.elapsed().as_secs_f32() % 3600.0;
        // Un solo oído para todo: oye la mezcla tal como sale, así el visual es el mismo suene una canción, la otra o las dos.
        let mut now = [0.0; 2048]; self.sh.heard(&mut now); let v = &mut self.x.v; v.ear.hear(Some(&|k: isize| now.get(k as usize).copied().unwrap_or(0.0)), 1024.0, self.sr, dt); let top = now.iter().fold(0.0f32, |t, x| t.max(x.abs())).min(1.0); v.loud = if top > v.loud { top } else { (v.loud - dt * 1.5).max(top) };
        let both = self.playing(0) && self.playing(1); let lead = if both { (self.xf > 0.5) as usize } else { self.playing(1) as usize }; let goal = if both { self.xf } else { lead as f32 }; let v = &mut self.x.v; v.hue += (goal - v.hue) * (dt * 2.0).min(1.0); let c = mix(pal().col[0], pal().col[1], v.hue);
        let beat = if self.decks[lead].track.is_some() { ((self.pos(lead) - self.first(lead)) / self.beat(lead)).rem_euclid(1.0) as f32 } else { 1.0 }; let mood = Mood { spec: self.x.v.ear.bands, time, beat, level: self.x.v.loud, tint: [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0) };
        let mut sides = [0, 1].map(|d| { let hide = self.x.v.hide[d]; let film = self.x.v.clips[d].as_ref().and_then(|c| c.1.picture()); /* Mientras abre el vídeo se queda en negro; el visual es para canciones sin imagen. */ let still = self.x.v.clips[d].as_ref().is_none_or(|c| c.1.blind()); let visual = self.visual_body().filter(|_| !hide && (still || film.is_some())); let mut fx: Steps = if hide || self.store.no_twin { vec![] } else { (0..3).map(|i| self.slot(d, i)).filter(|f| f.on).take(1).flat_map(|f| self.steps(twin(f.kind), f.amt)).collect() }; if let (true, Some(_), Some(v)) = (self.store.over, &film, visual) { fx.insert(0, (v.into(), 0.65)); }
            Side { film, visual, fx, mood } });
        let fx: Steps = self.store.vfx.iter().filter_map(|f| f.0.as_ref().map(|e| self.steps(e, f.1))).flatten().collect(); let (trans, k) = (self.store.vtrans as usize, self.x.v.k);
        // Sin vídeos de por medio no hay transición: queda un solo visual, con los efectos de los dos platos.
        let k = if sides.iter().all(|s| s.film.is_none() && s.visual.is_some()) { let [a, b] = &mut sides; a.fx.append(&mut b.fx); 0.0 } else { k }; let mut fail = None; if let Some(Ok(g)) = &mut self.x.v.gpu { if let Err(e) = g.render(sides, trans, k, &fx) { eprintln!("vídeo: {e}"); fail = Some(e); } } self.x.v.drawn = fail.is_none(); if let Some(e) = fail { self.x.v.gpu = Some(Err(e)); }
        if out { self.video_window(ctx); } ctx.request_repaint_after(Duration::from_millis(if out || (0..2).any(|d| self.playing(d)) { 16 } else { 33 }));
    }
    /// Las imágenes de la Tienda: una foto de cada visual y, si se pide, un efecto de imagen en movimiento.
    fn shop_tick(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let c = pal().col[0]; let tint = [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0); let v = &mut self.x.v; let time = v.born.elapsed().as_secs_f32() % 3600.0; let Ok(g) = v.gpu.get_or_insert_with(|| Gpu::new(frame)) else { return };
        if g.shoot(frame, tint) { ctx.request_repaint(); } if let Some(n) = v.peek { if let Some(b) = screen::effect(n) && let Err(e) = g.try_on(frame, b, time, tint) { eprintln!("vídeo: {n}: {e}"); v.peek = None; self.status = format!("Esta tarjeta gráfica no puede mostrar {n}"); } ctx.request_repaint_after(Duration::from_millis(33)); }
    }
    /// Foto de un visual.
    pub fn shot(&self, ui: &mut Ui, name: &str, w: f32) { let (q, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover()); ui.painter().rect_filled(q, 4.0, Color32::BLACK); if let Some(t) = self.x.v.gpu.as_ref().and_then(|g| g.as_ref().ok()).and_then(|g| g.shot(name)) { ui.painter().image(t, q, upright(), Color32::WHITE); } ui.painter().rect_stroke(q, 4.0, Stroke::new(1.0, pal().line), StrokeKind::Outside); }
    /// Antes y después de un efecto de imagen, debajo de su fila.
    pub fn peek(&self, ui: &mut Ui, name: &str) {
        if self.x.v.peek != Some(name) { return; } let ids = self.x.v.gpu.as_ref().and_then(|g| g.as_ref().ok()).and_then(|g| g.peeked()); let w = ((ui.available_width() - 14.0) / 2.0).min(300.0);
        ui.horizontal(|ui| for (i, s) in ["Sin efecto", "Con el efecto"].iter().enumerate() { let (q, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0 + 18.0), Sense::hover()); let b = r(q.left(), q.top(), w, w * 9.0 / 16.0); ui.painter().rect_filled(b, 4.0, Color32::BLACK); if let Some(t) = ids { ui.painter().image(t[i], b, upright(), Color32::WHITE); } text(ui, pos2(b.center().x, b.bottom() + 10.0), Align2::CENTER_CENTER, s, font(10.5), pal().dim, w); }); ui.add_space(6.0);
    }
    /// Pasos de un efecto por su nombre: de la app, combinado o de un archivo.
    fn steps(&self, name: &str, amt: f32) -> Steps {
        let bad = |n: &str| matches!(&self.x.v.gpu, Some(Ok(g)) if g.bad.iter().any(|b| b == n)); let own = |n: &str| screen::effect(n).filter(|_| !bad(n));
        if let Some(b) = own(name) { return vec![(b.into(), amt)]; } let Some(o) = self.store.own_fx.iter().find(|o| !o.sound && o.name == name) else { return vec![] };
        if !o.glsl.is_empty() { return vec![(o.glsl.as_str().into(), amt)]; } o.video.iter().filter_map(|(n, a)| { let b = own(n).or_else(|| self.store.own_fx.iter().find(|o| o.name == *n && !o.glsl.is_empty()).map(|o| o.glsl.as_str()))?; Some((b.into(), (a * amt / 0.6).clamp(0.0, 1.0))) }).collect()
    }
    fn visual_body(&self) -> Option<&'static str> { let b = screen::visual(&self.store.visual)?; if matches!(&self.x.v.gpu, Some(Ok(g)) if g.bad.contains(&self.store.visual)) { return None; } Some(b) }
    /// Visuales instalados: se ve uno solo, cuando la canción no trae vídeo.
    pub fn visuals(&self) -> Vec<&'static str> { SHOW.iter().enumerate().filter(|(i, e)| *i < 2 || self.store.got.contains(&format!("vfx.{}", e.0))).map(|(_, e)| e.0).chain(VISUALS.iter().map(|v| v.0)).collect() }
    pub fn use_visual(&mut self, name: &str) { self.store.visual = name.into(); self.x.v.hide = [false; 2]; if !self.x.v.out.load(Relaxed) { self.x.p.mix = 1; } self.touch(); }
    /// Quita la imagen de un plato o la devuelve en el punto donde va la canción.
    fn hide_video(&mut self, l: &[usize]) { let to = !l.iter().all(|d| self.x.v.hide[*d]); for d in l { self.x.v.hide[*d] = to; } }
    /// Efectos de imagen que salen en las listas: los de siempre, los instalados y los propios.
    pub fn video_effects(&self) -> Vec<String> { let got = |n: &str| self.store.got.contains(&format!("vfx.{n}")); screen::EFFECTS.iter().enumerate().filter(|(i, e)| *i < screen::BASE || got(e.0)).map(|(_, e)| e.0).chain(screen::MORE.iter().map(|m| m.0).filter(|n| got(n))).map(String::from).chain(self.store.own_fx.iter().filter(|o| !o.sound).map(|o| o.name.clone())).collect() }
    pub fn fx_on(&self, name: &str) -> bool { self.store.vfx.iter().any(|f| f.0.as_deref() == Some(name)) }
    /// Pone o quita un efecto de la imagen. Hay tres huecos; si están llenos, cambia el último.
    pub fn use_fx(&mut self, name: &str) { if self.fx_on(name) { self.drop_fx(name); return; } let i = self.store.vfx.iter().position(|f| f.0.is_none()).unwrap_or(2); self.store.vfx[i].0 = Some(name.into()); if !self.x.v.out.load(Relaxed) { self.x.p.mix = 1; } self.status = format!("{name} puesto en el vídeo"); self.touch(); }
    pub fn drop_fx(&mut self, name: &str) { for f in &mut self.store.vfx { if f.0.as_deref() == Some(name) { f.0 = None; } } self.touch(); }
    /// Lo que está saliendo ahora, para elegir efectos viéndolos.
    pub fn video_preview(&self, ui: &mut Ui, w: f32) { let (q, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover()); ui.painter().rect_filled(q, 4.0, Color32::BLACK); match &self.x.v.gpu { Some(Ok(g)) if self.x.v.drawn => { ui.painter().image(g.ids[2], q, upright(), Color32::WHITE); } Some(Err(e)) => { text(ui, q.center(), Align2::CENTER_CENTER, e, font(11.0), pal().dim, w - 16.0); } _ => {} } }
    fn video_window(&self, ctx: &egui::Context) {
        let Some(Ok(g)) = &self.x.v.gpu else { return }; let (tex, open) = (g.ids[2], self.x.v.out.clone());
        ctx.show_viewport_deferred(window(), egui::ViewportBuilder::default().with_title("404 Hz · Vídeo").with_app_id("404hz-nativa")/* Como diálogo, los escritorios de mosaico la dejan flotando en vez de partir la mesa en dos. */.with_window_type(egui::X11WindowType::Dialog).with_inner_size([960.0, 540.0]).with_min_inner_size([320.0, 180.0]), move |ui, _| {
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
        let cover = |ui: &Ui, q: Rect, x: &egui::Response, off: bool| { if off || x.hovered() { let c = q.center(); let k = (q.height() * 0.2).min(13.0); if !off { ui.painter().rect_filled(q, 0.0, Color32::from_black_alpha(110)); } let ink = if off { pal().dim } else { pal().ink }; if off { ui.painter().add(Shape::convex_polygon(vec![c + vec2(-k * 0.7, -k), c + vec2(k, 0.0), c + vec2(-k * 0.7, k)], ink, Stroke::NONE)); } else { for a in [-1.0, 1.0] { ui.painter().line_segment([c + vec2(-k, -k * a) * 0.7, c + vec2(k, k * a) * 0.7], Stroke::new(2.0, ink)); } } } };
        let x = ui.interact(big, ui.scope_id().with("monitor-salida"), Sense::click()); let off = self.x.v.hide == [true; 2]; cover(ui, big, &x, off); if x.on_hover_text(if off { "Pulsa para volver a poner el vídeo" } else { "Pulsa para quitar el vídeo" }).clicked() { self.hide_video(&[0, 1]); }
        for d in 0..2 {
            let q = r(if d == 0 { a.left() } else { a.right() - side }, a.top(), side, side * 9.0 / 16.0); view(ui, q, ids[d], pal().col[d]); let x = ui.interact(q, ui.scope_id().with(("monitor", d)), Sense::click()); let off = self.x.v.hide[d]; cover(ui, q, &x, off); if x.on_hover_text(if off { "Pulsa para volver a poner el vídeo de este plato" } else { "Pulsa para quitar el vídeo de este plato" }).clicked() { self.hide_video(&[d]); }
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
            // Visual: lo que se ve sin vídeo, uno solo. Los efectos van aparte, debajo.
            let w = a.width() * 0.62; let mut v = self.store.visual.clone(); let mut more = false; let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r(a.left(), y, w, 24.0))); egui::ComboBox::from_id_salt("visual").width(w).height(320.0).truncate().selected_text(if v.is_empty() { "Sin visual".into() } else { v.clone() }).show_ui(&mut c, |ui| { ui.selectable_value(&mut v, String::new(), "Sin visual"); for n in self.visuals() { ui.selectable_value(&mut v, n.into(), n); } ui.separator(); more = ui.button("Añadir más…").clicked(); }); if more { self.settings = true; self.x.tab = 5; } if v != self.store.visual { self.use_visual(&v); }
            let over = self.store.over; if button(ui, r(a.left() + w + g, y, a.width() - w - g, 24.0), "vover", "Encima", over.then_some(pal().hot), "Dibuja el visual también encima de los vídeos").clicked() { self.store.over = !over; self.touch(); } y += 30.0;
            let n = (((a.bottom() - 32.0 - y) / 28.0) as usize).clamp(1, 3);
            let all = self.video_effects(); for i in 0..n { let (mut e, mut amt) = self.store.vfx[i].clone(); let w = a.width() * 0.52; let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r(a.left(), y, w, 24.0))); egui::ComboBox::from_id_salt(("vfx", i)).width(w).height(320.0).truncate().selected_text(e.clone().unwrap_or("Sin efecto".into())).show_ui(&mut c, |ui| { ui.selectable_value(&mut e, None, "Sin efecto"); for n in &all { ui.selectable_value(&mut e, Some(n.clone()), n); } ui.separator(); if ui.button("Añadir más…").clicked() { self.settings = true; self.x.tab = 5; } }); fader(ui, r(a.left() + w + g, y + 2.0, a.width() - w - g, 20.0), ("vamt", i), &mut amt, 0.6, false); if (&e, amt) != (&self.store.vfx[i].0, self.store.vfx[i].1) { self.store.vfx[i] = (e, amt); self.touch(); } y += 28.0; }
        }
        let y = a.bottom() - 26.0; let h = (a.width() - g) / 2.0; let twin = !self.store.no_twin; if button(ui, r(a.left(), y, h, 26.0), "vtwin", "Efectos unidos", twin.then_some(pal().hot), "Cada efecto de sonido pone su efecto en el vídeo de ese plato").clicked() { self.store.no_twin = twin; self.touch(); }
        let on = self.x.v.out.load(Relaxed); if button(ui, r(a.right() - h, y, h, 26.0), "vout", if on { "Cerrar ventana" } else { "Ventana aparte" }, on.then_some(pal().col[1]), "Abre solo el vídeo que se está reproduciendo en otra ventana, para otra pantalla o el proyector").clicked() { self.x.v.out.store(!on, Relaxed); }
    }
    pub fn video_debug(&self) -> serde_json::Value { let v = &self.x.v; let frame: Vec<_> = v.clips.iter().map(|c| c.as_ref().and_then(|c| c.1.picture()).map(|p| p.0)).collect(); let fx: Vec<_> = self.store.vfx.iter().map(|f| f.0.clone()).collect(); serde_json::json!({ "drawn": v.drawn, "ear": [v.ear.bands[..20].iter().sum::<f32>(), v.ear.bands[36..].iter().sum::<f32>()], "shots": SHOW.iter().filter(|m| v.gpu.as_ref().and_then(|g| g.as_ref().ok()).is_some_and(|g| g.shot(m.0).is_some())).count(), "peek": v.peek, "demo": self.sh.demo.load(Relaxed), "hide": v.hide, "visual": self.store.visual, "warm": v.gpu.as_ref().and_then(|g| g.as_ref().ok()).map(|g| (g.warmed(), g.bad.len())), "gpu": v.gpu.as_ref().map(|g| g.is_ok()), "k": v.k, "out": v.out.load(Relaxed), "ready": v.ready, "frame": frame, "fx": fx, "part": v.setup.as_ref().map(|s| s.part.load(Relaxed)) }) }
}
