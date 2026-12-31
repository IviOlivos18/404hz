//! Efectos propios: crear combinaciones, traer archivos e instalar los de la Tienda.
use super::*;
use crate::{library::OwnFx, screen};
use super::config::group;
/// Combinaciones de sonido de la Tienda.
pub const COMBOS: [(&str, &str, &[(FxKind, f32)]); 6] = [
    ("Dub", "Eco largo con mucha sala", &[(FxKind::Echo, 0.7), (FxKind::Reverb, 0.55)]), ("Submarino", "Todo suena bajo el agua", &[(FxKind::Phaser, 0.8), (FxKind::Reverb, 0.6)]), ("Nave", "Metálico y con repeticiones", &[(FxKind::Flanger, 0.75), (FxKind::Echo, 0.45), (FxKind::Robot, 0.3)]),
    ("Radio vieja", "Voz rota de transistor", &[(FxKind::Dist, 0.6), (FxKind::Phaser, 0.3)]), ("Corte y eco", "Trocea el ritmo y lo deja sonando", &[(FxKind::Gate, 0.75), (FxKind::Echo, 0.5)]), ("Final épico", "Para cerrar una canción a lo grande", &[(FxKind::Flanger, 0.5), (FxKind::Reverb, 0.9), (FxKind::Echo, 0.6)]),
];
#[derive(Default)]
pub struct Maker { name: String, sound: bool, video: [(Option<String>, f32); 3], audio: [(Option<FxKind>, f32); 3] }
impl App {
    pub fn add_fx(&mut self, o: OwnFx) { self.store.own_fx.retain(|x| x.name != o.name || x.sound != o.sound); self.status = format!("Efecto «{}» añadido", o.name); self.store.own_fx.push(o); self.touch(); }
    /// Combinaciones de sonido que se pueden poner en un plato.
    pub fn sound_combos(&self) -> Vec<(String, Vec<(FxKind, f32)>)> { COMBOS.iter().filter(|c| self.store.got.contains(&format!("sfx.{}", c.0))).map(|c| (c.0.to_string(), c.2.to_vec())).chain(self.store.own_fx.iter().filter(|o| o.sound).map(|o| (o.name.clone(), o.audio.clone()))).collect() }
    /// Pone una combinación en los tres huecos del plato.
    pub fn put_combo(&mut self, d: usize, l: &[(FxKind, f32)], on: bool) { for i in 0..3 { let mut f = self.slot(d, i); match l.get(i) { Some((k, a)) => (f.kind, f.amt, f.on) = (*k, *a, on), None => f.on = false } self.set_slot(d, i, f); } }
    /// Botón para oír un efecto con un ritmo de muestra. Con una canción sonando no hace nada, para no colarse en la mezcla.
    pub fn listen(&mut self, ui: &mut Ui, name: &'static str, l: &'static [(FxKind, f32)]) {
        let busy = self.playing(0) || self.playing(1); let on = !busy && self.x.demo == Some(name) && self.sh.demo.load(Relaxed); let (q, x) = ui.allocate_exact_size(vec2(28.0, 26.0), if busy { Sense::hover() } else { Sense::click() }); let p = ui.painter(); let ink = if busy { mix(pal().panel, pal().dim, 0.45) } else if on { pal().well } else { pal().ink };
        p.rect(q, 5.0, if on { pal().hot } else { mix(pal().panel, pal().ink, if x.hovered() && !busy { 0.18 } else { 0.08 }) }, Stroke::new(1.0, pal().line), StrokeKind::Inside); let c = q.center(); if on { p.rect_filled(Rect::from_center_size(c, vec2(9.0, 9.0)), 1.0, ink); } else { p.add(Shape::convex_polygon(vec![c + vec2(-4.0, -5.5), c + vec2(6.0, 0.0), c + vec2(-4.0, 5.5)], ink, Stroke::NONE)); }
        let x = x.on_hover_text(if busy { "Pausa la canción para escucharlo" } else if on { "Parar" } else { "Escuchar cómo suena" }); x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !busy, format!("Escuchar {name}")));
        if on { ui.ctx().request_repaint_after(Duration::from_millis(100)); } if !x.clicked() { return; } if on { self.send(Cmd::Demo(None)); return; }
        self.x.demo = Some(name); self.sh.demo.store(true, Relaxed); let (sh, sr, c) = (self.sh.clone(), self.sr as f32, ui.ctx().clone()); std::thread::spawn(move || { sh.send(Cmd::Demo(Some(Arc::new(crate::dsp::demo(l, sr))))); c.request_repaint(); });
    }
    /// Un archivo con el cuerpo de un efecto en GLSL. Se prueba en la tarjeta gráfica antes de guardarlo.
    pub fn fx_file(&mut self, p: &Path) {
        let body = match std::fs::metadata(p).and_then(|m| if m.len() > 20_000 { Err(std::io::Error::other("es demasiado grande")) } else { std::fs::read_to_string(p) }) { Ok(b) => b, Err(e) => { self.status = format!("No se pudo leer el efecto: {e}"); return; } };
        let first = body.lines().next().unwrap_or("").trim().strip_prefix("//").map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && n.chars().count() <= 24); let name = self.free_name(first.unwrap_or_else(|| p.file_stem().unwrap_or_default().to_string_lossy().chars().take(24).collect())); self.x.v.check = Some((name, body)); self.x.ctx.request_repaint();
    }
    /// Un nombre de la app no se puede pisar.
    fn free_name(&self, n: String) -> String { if screen::effect(&n).is_some() || COMBOS.iter().any(|c| c.0 == n) { format!("{n} mío") } else { n } }
    pub fn effects_tab(&mut self, ui: &mut Ui) {
        let all = self.video_effects(); let mut save = None;
        let chip = |ui: &mut Ui, n: &str, on: bool| ui.add(egui::Button::new(egui::RichText::new(n).size(11.0).color(if on { pal().well } else { pal().ink })).fill(if on { pal().hot } else { mix(pal().panel, pal().ink, 0.10) }).min_size(vec2(0.0, 24.0))).clicked();
        group(ui, "Visual", |ui| { ui.horizontal_top(|ui| { self.video_preview(ui, 248.0); ui.add_space(8.0); ui.vertical(|ui| { ui.set_width(ui.available_width()); ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(5.0, 5.0); if chip(ui, "Ninguno", self.store.visual.is_empty()) { self.use_visual(""); } for n in self.visuals() { if chip(ui, n, self.store.visual == n) { self.use_visual(n); } } }); ui.add_space(4.0); if ui.checkbox(&mut self.store.over, "También encima de los vídeos").changed() { self.touch(); } }); });
            ui.add_space(4.0); ui.weak("Dibuja la canción cuando no trae vídeo. Se ve uno a la vez."); });
        group(ui, "Efectos de imagen", |ui| { ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(5.0, 5.0); for n in &all { if chip(ui, n, self.fx_on(n)) { self.use_fx(n); } } }); ui.add_space(4.0); ui.weak("Transforman lo que se ve. Pulsa para poner o quitar; caben tres a la vez."); });
        group(ui, "Crear un efecto", |ui| {
            let m = &mut self.x.maker; ui.horizontal(|ui| { ui.selectable_value(&mut m.sound, false, "Vídeo"); ui.selectable_value(&mut m.sound, true, "Sonido"); ui.add_space(10.0); ui.add(egui::TextEdit::singleline(&mut m.name).hint_text("Nombre del efecto").char_limit(24).desired_width(220.0).margin(vec2(8.0, 6.0))); }); ui.add_space(4.0); ui.weak("Une hasta tres efectos y elige la fuerza de cada uno."); ui.add_space(2.0);
            for i in 0..3 { ui.horizontal(|ui| {
                let amt = if m.sound { let (e, a) = &mut m.audio[i]; egui::ComboBox::from_id_salt(("crear-s", i)).width(200.0).selected_text(e.map_or("Nada", |e| e.name())).show_ui(ui, |ui| { ui.selectable_value(e, None, "Nada"); for (k, n) in FxKind::ALL { ui.selectable_value(e, Some(k), n); } }); a }
                    else { let (e, a) = &mut m.video[i]; egui::ComboBox::from_id_salt(("crear-v", i)).width(200.0).height(260.0).selected_text(e.clone().unwrap_or("Nada".into())).show_ui(ui, |ui| { ui.selectable_value(e, None, "Nada"); for n in &all { ui.selectable_value(e, Some(n.clone()), n); } }); a };
                if *amt == 0.0 { *amt = 0.6; } let (q, _) = ui.allocate_exact_size(vec2(230.0, 26.0), Sense::hover()); fader(ui, q.shrink2(vec2(0.0, 3.0)), ("crear-f", i), amt, 0.6, false); ui.weak(format!("{:.0} %", *amt * 100.0)); }); }
            let some = if m.sound { m.audio.iter().any(|a| a.0.is_some()) } else { m.video.iter().any(|a| a.0.is_some()) }; ui.add_space(4.0);
            if ui.add_enabled(some && !m.name.trim().is_empty(), egui::Button::new("Guardar efecto")).clicked() { save = Some(OwnFx { name: m.name.trim().into(), sound: m.sound, video: if m.sound { vec![] } else { m.video.iter().filter_map(|(e, a)| Some((e.clone()?, *a))).collect() }, audio: if m.sound { m.audio.iter().filter_map(|(e, a)| Some(((*e)?, *a))).collect() } else { vec![] }, ..Default::default() }); }
        });
        if let Some(mut o) = save { o.name = self.free_name(o.name); self.add_fx(o); self.x.maker = Maker { sound: self.x.maker.sound, ..Default::default() }; }
        let mut gone = None; group(ui, "Mis efectos", |ui| {
            if self.store.own_fx.is_empty() { ui.weak("Aquí saldrán los que crees o traigas de un archivo."); }
            for (i, o) in self.store.own_fx.iter().enumerate() { ui.horizontal(|ui| { ui.strong(&o.name); ui.weak(if o.sound { "Sonido · ".to_string() + &o.audio.iter().map(|a| a.0.name()).collect::<Vec<_>>().join(" + ") } else if !o.glsl.is_empty() { "Vídeo · de un archivo".into() } else { "Vídeo · ".to_string() + &o.video.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(" + ") }); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button("Quitar").clicked() { gone = Some(i); }); }); }
        });
        if let Some(i) = gone { let o = self.store.own_fx.remove(i); if !o.sound { self.drop_fx(&o.name); } self.touch(); }
        ui.horizontal(|ui| { if ui.button("Añadir desde un archivo…").on_hover_text("Un efecto de vídeo en GLSL, en un archivo .glsl o .txt").clicked() { let c = ui.ctx().clone(); self.pick(Pick::Effect, &c); } if ui.button("Ver más en la Tienda").clicked() { self.x.tab = 5; } });
        ui.add_space(6.0); ui.weak("Los de vídeo salen en Mezclador, Vídeo. Los de sonido, en el menú de efectos de cada plato.");
    }
}
