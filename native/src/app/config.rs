//! Ventana de Configuración: secciones a la izquierda y opciones agrupadas en tarjetas a la derecha.
use super::*;
const TABS: [(&str, usize, Icon, &str, &str); 10] = [
    ("Tu cabina", 8, Icon::Home, "General", "Tu nombre y datos de la app."), ("", 0, Icon::Phones, "Audio", "Por dónde suena la mezcla y cómo escuchas en los audífonos."), ("", 1, Icon::Sliders, "Controlador", "Conecta tu mesa MIDI y asigna sus mandos."), ("", 9, Icon::Film, "Efectos", "Crea efectos de vídeo y de sonido, o trae los tuyos."), ("", 2, Icon::Keys, "Teclado", "Qué hace cada tecla. Puedes cambiarlas todas."), ("", 3, Icon::Mobile, "Teléfono", "Platos, mezclador, sampler y tu música en el navegador, sin instalar nada."), ("", 4, Icon::Calendar, "Calendario", "Programa música, listas y recordatorios."),
    ("Apariencia", 7, Icon::Screen, "Vista", "Qué paneles se ven y cómo se dibujan las ondas."), ("", 6, Icon::Drop, "Colores", "El tema, los golpes de la canción y cada plato."), ("", 5, Icon::Bag, "Tienda", "Efectos, temas y sonidos de 404 Hz, gratis."),
];
pub fn group(ui: &mut Ui, title: &str, f: impl FnOnce(&mut Ui)) {
    if !title.is_empty() { ui.label(egui::RichText::new(title).font(bold(11.5)).color(pal().dim)); ui.add_space(3.0); }
    egui::Frame::new().fill(mix(pal().panel, pal().ink, 0.035)).stroke(Stroke::new(1.0, mix(pal().panel, pal().line, 0.7))).corner_radius(8.0).inner_margin(14.0).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui); }); ui.add_space(14.0);
}
fn rule(ui: &mut Ui) { ui.add_space(3.0); let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover()); ui.painter().hline(q.x_range(), q.center().y, Stroke::new(1.0, mix(pal().panel, pal().line, 0.6))); ui.add_space(3.0); }
/// Nombre y explicación a la izquierda, el control a la derecha.
fn row(ui: &mut Ui, name: &str, about: &str, wide: f32, f: impl FnOnce(&mut Ui)) {
    if about.is_empty() { ui.horizontal(|ui| { ui.set_min_height(26.0); ui.label(egui::RichText::new(name).font(bold(12.5))); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), f); }); return; }
    ui.horizontal(|ui| { let w = ui.available_width() - wide - 16.0; ui.vertical(|ui| { ui.set_width(w); ui.spacing_mut().item_spacing.y = 2.0; ui.label(egui::RichText::new(name).font(bold(12.5))); ui.weak(about); }); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), f); });
}
fn switch(ui: &mut Ui, on: bool, name: &str) -> bool {
    let (q, x) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click()); let x = x.on_hover_cursor(egui::CursorIcon::PointingHand); x.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    let k = ui.ctx().animate_bool(x.id, on); let p = ui.painter(); p.rect(q, 10.0, mix(pal().well, pal().col[1], k), Stroke::new(1.0, if x.hovered() || x.has_focus() { pal().ink } else { mix(pal().line, pal().col[1], k) }), StrokeKind::Inside); p.circle_filled(pos2(q.left() + 10.0 + 16.0 * k, q.center().y), 6.5, mix(pal().dim, pal().well, k)); x.clicked()
}
fn segments(ui: &mut Ui, id: &str, l: &[&str], cur: usize, w: f32) -> Option<usize> {
    let (q, _) = ui.allocate_exact_size(vec2(w * l.len() as f32 + 4.0, 28.0), Sense::hover()); ui.painter().rect(q, 6.0, pal().well, Stroke::new(1.0, pal().line), StrokeKind::Inside); let mut hit = None;
    for (i, s) in l.iter().enumerate() { let look = if i == cur { Look { fill: pal().hot, ink: pal().well, strong: true, ..flat() } } else { Look { fill: Color32::TRANSPARENT, ..flat() } }; if button_as(ui, r(q.left() + 2.0 + i as f32 * w, q.top() + 2.0, w, 24.0), (id, i), s, look, "").clicked() { hit = Some(i); } } hit
}

/// Lo que «Cancelar» devuelve a como estaba. Se ve al momento, menos el sonido, que espera a «Aplicar» o «Aceptar».
#[derive(Clone, PartialEq)]
struct Prefs { dj: String, no_hello: bool, theme: usize, own: [Option<[u8; 3]>; 4], view: usize, off: [u8; 3], wave: u8, wave_h: u8, keymap: usize, keys: [HashMap<String, String>; 2], start_reset: bool, hits: [Option<[u8; 3]>; 3], no_marks: bool, midi: HashMap<String, crate::midi::Own> }
pub struct Draft { old: Prefs, routes: Vec<Route>, warn: bool }
const SIGNALS: [&str; 4] = ["Master", "Audífonos", "Plato A", "Plato B"];

impl App {
    fn prefs(&self) -> Prefs { let s = &self.store; Prefs { dj: s.dj.clone(), no_hello: s.no_hello, theme: s.theme, own: s.own, view: s.view, off: s.off, wave: s.wave, wave_h: s.wave_h, keymap: s.keymap, keys: s.keys.clone(), start_reset: s.start_reset, hits: s.hits, no_marks: s.no_marks, midi: s.midi.clone() } }
    fn changed(&self) -> bool { self.x.cfg.as_ref().is_some_and(|c| c.routes != self.store.routes || c.old != self.prefs()) }
    /// Lo elegido no es lo que suena: alguna tarjeta falló y hay que poder intentarlo otra vez.
    fn silent(&self, l: &[Route]) -> bool { self.routes != l || self.out.as_ref().is_none_or(|o| !o.warn.is_empty()) }
    fn apply(&mut self) {
        let new = self.prefs(); let Some(c) = &mut self.x.cfg else { return }; c.old = new; c.warn = false; let l = c.routes.clone(); if l != self.store.routes || self.silent(&l) { self.reopen(l.clone()); self.store.routes = l; } self.touch();
    }
    fn cancel(&mut self, ctx: &egui::Context) {
        let Some(c) = self.x.cfg.take() else { return }; let p = c.old; let look = (p.theme, p.own) != (self.store.theme, self.store.own); if let Some(m) = &mut self.x.midi && p.midi != self.store.midi { m.restore(p.midi.clone()); }
        let s = &mut self.store; (s.dj, s.no_hello, s.theme, s.own, s.view, s.off, s.wave, s.wave_h, s.keymap, s.keys, s.start_reset, s.hits, s.no_marks, s.midi) = (p.dj, p.no_hello, p.theme, p.own, p.view, p.off, p.wave, p.wave_h, p.keymap, p.keys, p.start_reset, p.hits, p.no_marks, p.midi); if look { set_look(ctx, self.store.theme, &self.store.own); } self.touch();
    }
    pub fn settings_window(&mut self, ctx: &egui::Context) {
        // Cerrar con cambios pendientes avisa una vez; a la segunda los descarta.
        if !self.settings { if self.changed() && !self.x.cfg.as_ref().unwrap().warn { self.x.cfg.as_mut().unwrap().warn = true; self.settings = true; } else { if self.x.wiz.is_some() { self.stop_learning(""); } self.cancel(ctx); return; } }
        if self.x.cfg.is_none() { self.find_cards(); self.x.cfg = Some(Draft { old: self.prefs(), routes: self.store.routes.clone(), warn: false }); } let mut end = None;
        if self.x.tab != 2 { self.x.learn_key = None; } let mut open = true; let size = vec2(880.0, 600.0_f32.min(ctx.content_rect().height() - 24.0));
        egui::Window::new("Configuración").title_bar(false).resizable(false).fixed_size(size).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().line)).corner_radius(10.0).shadow(egui::Shadow { offset: [0, 10], blur: 40, spread: 4, color: Color32::from_black_alpha(150) })).show(ctx, |ui| {
            let (q, _) = ui.allocate_exact_size(size, Sense::hover()); let side = r(q.left() + 1.0, q.top() + 1.0, 189.0, q.height() - 2.0); ui.painter().rect_filled(side, CornerRadius { nw: 9, sw: 9, ne: 0, se: 0 }, pal().bg); ui.painter().vline(side.right(), side.y_range(), Stroke::new(1.0, pal().line));
            text(ui, pos2(side.left() + 18.0, side.top() + 28.0), Align2::LEFT_CENTER, "Configuración", bold(15.0), pal().ink, 160.0); let mut y = side.top() + 50.0;
            for (head, i, icon, name, _) in TABS { if !head.is_empty() { y += 10.0; text(ui, pos2(side.left() + 18.0, y + 8.0), Align2::LEFT_CENTER, head, bold(10.0), pal().dim, 150.0); y += 22.0; } let on = self.x.tab == i; let b = r(side.left() + 8.0, y, side.width() - 16.0, 32.0);
                if button_as(ui, b, ("seccion", i), "", Look { fill: if on { mix(pal().bg, pal().ink, 0.12) } else { Color32::TRANSPARENT }, ..flat() }, "").clicked() && !on { self.x.tab = i; if i == 0 { self.find_cards(); } if i != 1 && self.x.wiz.is_some() { self.stop_learning(""); } }
                if on { ui.painter().rect_filled(r(b.left(), b.top() + 8.0, 3.0, 16.0), 1.5, pal().hot); } glyph(ui, icon, pos2(b.left() + 20.0, b.center().y), if on { pal().hot } else { pal().dim }); text(ui, pos2(b.left() + 38.0, b.center().y), Align2::LEFT_CENTER, name, if on { bold(12.5) } else { font(12.5) }, pal().ink, 120.0); y += 34.0; }
            let t = TABS.iter().find(|t| t.1 == self.x.tab).unwrap_or(&TABS[0]); let x0 = side.right() + 24.0; text(ui, pos2(x0, q.top() + 28.0), Align2::LEFT_CENTER, t.3, bold(17.0), pal().ink, 400.0); text(ui, pos2(x0, q.top() + 50.0), Align2::LEFT_CENTER, t.4, font(12.0), pal().dim, 560.0);
            let c = r(q.right() - 44.0, q.top() + 16.0, 28.0, 28.0); if button_as(ui, c, "cerrar", "", Look { fill: Color32::TRANSPARENT, ..flat() }, "Cerrar (Esc)").clicked() { open = false; } glyph(ui, Icon::Cross, c.center(), pal().ink);
            let body = Rect::from_min_max(pos2(x0, q.top() + 76.0), pos2(q.right() - 22.0, q.bottom() - 66.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body).id_salt(("cuerpo", self.x.tab)), |ui| { ui.set_clip_rect(body.expand(3.0)); let s = ui.style_mut(); s.spacing.interact_size.y = 28.0; s.spacing.button_padding = vec2(12.0, 5.0); s.spacing.item_spacing.y = 6.0; for f in s.text_styles.values_mut() { f.size = f.size.max(12.0); }
                match self.x.tab { 1 => self.controller_tab(ui), 2 => self.keys_tab(ui), 3 => self.phone_tab(ui), 4 => self.agenda_body(ui), 5 => self.shop_tab(ui), i => { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| { ui.set_width(ui.available_width() - 6.0); match i { 0 => self.audio_tab(ui), 6 => self.look_tab(ui), 9 => self.effects_tab(ui), 7 => self.view_tab(ui), _ => self.general_tab(ui) } }); } } });
            let bar = r(side.right(), q.bottom() - 54.0, q.right() - side.right(), 54.0); ui.painter().hline(bar.x_range(), bar.top(), Stroke::new(1.0, pal().line)); let on = self.changed(); let c = self.x.cfg.as_ref().unwrap(); let again = on || self.silent(&c.routes);
            let (s, k) = if c.warn && on { ("Tienes cambios sin aceptar.", pal().hot) } else if on { ("Hay cambios sin aceptar.", pal().dim) } else { ("", pal().dim) }; text(ui, pos2(x0, bar.center().y), Align2::LEFT_CENTER, s, font(12.0), k, 270.0);
            let y = bar.top() + 10.0; let x = q.right() - 22.0; let off = |l: Look| if again { l } else { Look { ink: mix(pal().panel, pal().dim, 0.6), ..l } };
            if button_as(ui, r(x - 116.0, y, 116.0, 34.0), "aceptar", "Aceptar", Look { fill: pal().col[0], ink: pal().well, strong: true, font: 13.0, ..flat() }, "").clicked() { end = Some(0); } if button_as(ui, r(x - 224.0, y, 100.0, 34.0), "aplicar", "Aplicar", off(Look { font: 13.0, ..hollow() }), "").clicked() && again { end = Some(1); } if button_as(ui, r(x - 332.0, y, 100.0, 34.0), "cancelar", "Cancelar", Look { font: 13.0, ..hollow() }, "").clicked() { end = Some(2); }
        }); if !open { self.settings = false; }
        match end { Some(1) => self.apply(), Some(k) => { if self.x.wiz.is_some() { self.stop_learning(""); } if k == 0 { self.apply(); self.x.cfg = None; } else { self.cancel(ctx); } self.settings = false; } None => {} }
    }
    fn general_tab(&mut self, ui: &mut Ui) {
        group(ui, "Perfil", |ui| row(ui, "Nombre de DJ", "Se muestra arriba, junto al logo, y en el nombre de tus grabaciones.", 240.0, |ui| if ui.add(TextEdit::singleline(&mut self.store.dj).desired_width(224.0).margin(egui::Margin::symmetric(10, 6)).hint_text("Tu nombre").char_limit(40)).changed() { self.touch(); }));
        group(ui, "Acerca de", |ui| { row(ui, "404 Hz", &format!("Creado por {}", hello::AUTHOR), 100.0, |ui| { ui.weak(env!("CARGO_PKG_VERSION")); }); ui.add_space(4.0); let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover()); self.links(ui, q, false); rule(ui); row(ui, "Bienvenida", "Se muestra al abrir la app.", 60.0, |ui| if switch(ui, !self.store.no_hello, "Bienvenida al abrir") { self.store.no_hello ^= true; self.touch(); }); rule(ui); row(ui, "Datos guardados", &Store::file().display().to_string(), 90.0, |ui| if ui.button("Copiar").clicked() { ui.ctx().copy_text(Store::file().display().to_string()); self.status = "Ruta copiada".into(); }); });
    }
    /// Tabla como la de una cabina: qué señal sale por qué tarjeta y qué canales.
    fn audio_tab(&mut self, ui: &mut Ui) {
        let mut l = self.x.cfg.as_ref().map(|c| c.routes.clone()).unwrap_or_default(); let card = l.first().and_then(|r| r.card.clone());
        group(ui, "Conexión", |ui| { const L: [&str; 4] = ["Altavoces", "Con audífonos", "Cable partido", "Mezclador externo"]; let cur = output::shape(&l); if let Some(i) = segments(ui, "conexion", &L, cur.unwrap_or(9), 150.0).filter(|i| Some(*i) != cur) { l = output::preset(i as u8, card.clone()); }
            let cur = output::shape(&l); ui.add_space(4.0); ui.horizontal(|ui| { ui.label("Seleccionada:"); ui.strong(cur.map_or("Reparto propio", |i| L[i])); }); });
        group(ui, "Salidas", |ui| { let w = [130.0, 262.0, 104.0]; let mut gone = None; ui.horizontal(|ui| { for (s, w) in ["Señal", "Tarjeta de sonido", "Canales"].iter().zip(w) { let (q, _) = ui.allocate_exact_size(vec2(w, 16.0), Sense::hover()); text(ui, q.left_center(), Align2::LEFT_CENTER, s, bold(11.0), pal().dim, w); } }); let many = l.len() > 1;
            for (i, x) in l.iter_mut().enumerate() { ui.horizontal(|ui| { let cell = |ui: &mut Ui, w: f32, f: &mut dyn FnMut(&mut Ui)| { ui.allocate_ui_with_layout(vec2(w, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_min_width(w); f(ui); }); };
                cell(ui, w[0], &mut |ui| { egui::ComboBox::from_id_salt(("senal", i)).width(w[0] - 4.0).selected_text(SIGNALS[x.src as usize & 3]).show_ui(ui, |ui| for (k, s) in SIGNALS.iter().enumerate() { ui.selectable_value(&mut x.src, k as u8, *s); }); });
                cell(ui, w[1], &mut |ui| { egui::ComboBox::from_id_salt(("tarjeta", i)).width(w[1] - 4.0).truncate().selected_text(x.card.clone().unwrap_or("La del sistema".into())).show_ui(ui, |ui| { ui.selectable_value(&mut x.card, None, "La del sistema"); for (d, n) in &self.devices { let s = if *n > 2 { format!("{d} · {n} canales") } else { d.clone() }; ui.selectable_value(&mut x.card, Some(d.clone()), s); } }); });
                // La del sistema no dice cuántos canales tiene de verdad: se ofrecen cuatro.
                let ch = x.card.as_ref().map_or(4, |c| self.devices.iter().find(|d| d.0 == *c).map_or(4, |d| d.1.clamp(2, 8))) as u8;
                cell(ui, w[2], &mut |ui| { egui::ComboBox::from_id_salt(("canales", i)).width(w[2] - 4.0).selected_text(output::to_name(x.to)).show_ui(ui, |ui| for t in (0..ch / 2).chain(output::MONO..output::MONO + ch) { ui.selectable_value(&mut x.to, t, output::to_name(t)); }); });
                if many && ui.button("Quitar").clicked() { gone = Some(i); } }); }
            // Los audífonos siempre tienen su fila, aunque estén apagados.
            if !l.iter().any(|r| r.src == output::CUE) { ui.horizontal(|ui| { let (q, _) = ui.allocate_exact_size(vec2(w[0], 30.0), Sense::hover()); text(ui, pos2(q.left() + 10.0, q.center().y), Align2::LEFT_CENTER, "Audífonos", font(12.0), pal().ink, w[0]);
                let mut pick = None; egui::ComboBox::from_id_salt("sin-audifonos").width(w[1] - 4.0).truncate().selected_text("Sin audífonos").show_ui(ui, |ui| { if ui.selectable_label(false, "La del sistema").clicked() { pick = Some((None, 2)); } for (d, n) in &self.devices { if ui.selectable_label(false, if *n > 2 { format!("{d} · {n} canales") } else { d.clone() }).clicked() { pick = Some((Some(d.clone()), *n)); } } });
                // En la misma tarjeta que otra señal van por 3 y 4; en una propia de dos canales, por 1 y 2.
                if let Some((card, n)) = pick { let to = (n >= 4 || l.iter().any(|r| r.card == card && r.to == 0)) as u8; l.push(Route { src: output::CUE, card, to }); } }); }
            if let Some(i) = gone { l.remove(i); } ui.add_space(4.0); ui.horizontal(|ui| { if l.len() < 8 && ui.button("Añadir salida").clicked() { let src = (0..4).find(|s| !l.iter().any(|r| r.src == *s)).unwrap_or(0); l.push(Route { src, card: l.last().and_then(|r| r.card.clone()), to: (l.len() as u8).min(1) }); } if ui.button(if self.x.cards.is_some() { "Buscando…" } else { "Buscar tarjetas" }).clicked() { self.find_cards(); } }); });
        let main = l.iter().find(|r| r.src == output::MASTER).or(l.first()).and_then(|r| r.card.clone()); if l.iter().any(|r| r.card != main) { ui.colored_label(pal().hot, "Con dos tarjetas, la segunda suena unas centésimas después del Master."); ui.add_space(6.0); }
        ui.weak(match &self.out { Some(o) => format!("Ahora: {} · {:.0} Hz · {} canales{}", o.name, o.sr, o.channels, if o.latency_ms > 0.0 { format!(" · bloque de {:.1} ms", o.latency_ms) } else { String::new() }), None => "Ahora no hay ninguna salida de sonido.".into() }); if let Some(o) = &self.out && !o.warn.is_empty() { ui.colored_label(pal().hot, &o.warn); }
        if let Some(c) = &mut self.x.cfg { c.routes = l; }
    }
    fn view_tab(&mut self, ui: &mut Ui) {
        let v = self.store.view % 3; group(ui, "", |ui| { let n = VIEWS.map(|v| v.0); row(ui, "Vista", "Cada una recuerda sus propios paneles.", 300.0, |ui| if let Some(i) = segments(ui, "vistas", &n, v, 94.0) { self.store.view = i; self.touch(); }); });
        group(ui, "Paneles visibles", |ui| for (i, (bit, s)) in side::PARTS.iter().enumerate() { if i > 0 { rule(ui); } row(ui, s, "", 60.0, |ui| if switch(ui, self.store.off[v] & bit == 0, s) { self.store.off[v] ^= bit; self.touch(); }); });
        group(ui, "Ondas", |ui| { row(ui, "Estilo", "", 300.0, |ui| if let Some(i) = segments(ui, "estilo", &panels::WAVE_STYLES, self.store.wave as usize % 3, 94.0) { self.store.wave = i as u8; self.touch(); }); rule(ui); let cur = [1, 0, 2].iter().position(|h| *h == self.store.wave_h).unwrap_or(1); row(ui, "Altura", "", 300.0, |ui| if let Some(i) = segments(ui, "altura", &["Bajas", "Normales", "Altas"], cur, 94.0) { self.store.wave_h = [1, 0, 2][i]; self.touch(); }); });
        if ui.button("Restablecer vista").clicked() { self.store.off[v] = VIEWS[v].1; (self.store.wave, self.store.wave_h) = (1, 0); self.touch(); }
    }
    fn look_tab(&mut self, ui: &mut Ui) {
        let mut ch = false; group(ui, "Tema", |ui| { ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(10.0, 10.0); for (i, (n, _, c)) in THEMES.iter().enumerate() { if i > 0 && self.store.theme != i && !self.store.got.contains(&format!("tema.{n}")) { continue; } let (q, _) = ui.allocate_exact_size(vec2(138.0, 78.0), Sense::hover()); let on = self.store.theme == i; let x = button_as(ui, q, ("tema", i), "", if on { Look { edge: pal().hot, ..hollow() } } else { hollow() }, ""); let w = (q.width() - 16.0) / c.len() as f32; for (k, c) in c.iter().enumerate() { ui.painter().rect_filled(r(q.left() + 8.0 + k as f32 * w, q.top() + 8.0, w, 40.0), 0.0, Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, *c as u8)); } text(ui, pos2(q.left() + 10.0, q.bottom() - 15.0), Align2::LEFT_CENTER, n, if on { bold(11.5) } else { font(11.5) }, if on { pal().hot } else { pal().ink }, 120.0); if x.clicked() { self.store.theme = i; self.store.own = [None; 4]; ch = true; } } }); ui.add_space(6.0); if ui.button("Más temas en la Tienda").clicked() { self.x.tab = 5; } });
        group(ui, "Golpes de la canción", |ui| { for (i, (s, about, c)) in hits::BANDS.iter().enumerate() { row(ui, s, about, 150.0, |ui| { ui.spacing_mut().interact_size.x = 54.0; let mut v = self.store.hits[i].unwrap_or(*c); if ui.color_edit_button_srgb(&mut v).changed() { self.store.hits[i] = Some(v); self.store.wave = 1; self.touch(); } if self.store.hits[i].is_some() && ui.button("Quitar").clicked() { self.store.hits[i] = None; self.touch(); } }); rule(ui); }
            row(ui, "Pintar la onda con estos colores", "Si no, usa el color de cada plato.", 60.0, |ui| if switch(ui, self.store.wave % 3 == 1, "Onda por colores") { self.store.wave = (self.store.wave % 3 != 1) as u8; self.touch(); }); rule(ui); row(ui, "Marcar cada golpe", "Tres filas sobre la onda: agudos, medios y graves.", 60.0, |ui| if switch(ui, !self.store.no_marks, "Marcar cada golpe") { self.store.no_marks ^= true; self.touch(); }); });
        let p = pal(); group(ui, "Tus colores", |ui| for (i, (s, d, c)) in [("Plato A", "", p.col[0]), ("Plato B", "", p.col[1]), ("Realce", "Avisos y lo que está seleccionado", p.hot), ("Fondo", "Siempre oscuro, para que se lea en cabina", p.bg)].iter().enumerate() { if i > 0 { rule(ui); } row(ui, s, d, 150.0, |ui| { ui.spacing_mut().interact_size.x = 54.0; let mut v = self.store.own[i].unwrap_or([c.r(), c.g(), c.b()]); if ui.color_edit_button_srgb(&mut v).changed() { self.store.own[i] = Some(v); ch = true; } if self.store.own[i].is_some() && ui.button("Quitar").clicked() { self.store.own[i] = None; ch = true; } }); });
        if ui.add_enabled(self.store.own.iter().any(|c| c.is_some()), egui::Button::new("Restablecer colores")).clicked() { self.store.own = [None; 4]; ch = true; } if ch { set_look(ui.ctx(), self.store.theme, &self.store.own); self.touch(); }
    }
}
