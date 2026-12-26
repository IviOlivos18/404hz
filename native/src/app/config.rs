//! Ventana de Configuración: secciones a la izquierda y opciones agrupadas en tarjetas a la derecha.
use super::*;
const TABS: [(&str, usize, Icon, &str, &str); 9] = [
    ("Tu cabina", 8, Icon::Home, "General", "Tu nombre y datos de la app."), ("", 0, Icon::Phones, "Audio", "Por dónde suena la mezcla y cómo escuchas en los audífonos."), ("", 1, Icon::Sliders, "Controlador", "Conecta tu mesa MIDI y asigna sus mandos."), ("", 2, Icon::Keys, "Teclado", "Qué hace cada tecla. Puedes cambiarlas todas."), ("", 3, Icon::Mobile, "Teléfono", "Platos, mezclador, sampler y tu música en el navegador, sin instalar nada."), ("", 4, Icon::Calendar, "Calendario", "Programa música, listas y recordatorios."),
    ("Apariencia", 7, Icon::Screen, "Vista", "Qué paneles se ven y cómo se dibujan las ondas."), ("", 6, Icon::Drop, "Colores", "El tema y los colores de cada plato."), ("", 5, Icon::Bag, "Tienda", "Temas y sonidos propios de 404 Hz, gratis."),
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
fn choice(ui: &mut Ui, id: &str, on: bool, name: &str, about: &str) -> bool {
    let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover()); let x = button_as(ui, q, id, "", if on { Look { fill: mix(pal().panel, pal().hot, 0.13), edge: pal().hot, ..flat() } } else { hollow() }, ""); let c = pos2(q.left() + 19.0, q.center().y); ui.painter().circle_stroke(c, 6.5, Stroke::new(1.5, if on { pal().hot } else { pal().dim })); if on { ui.painter().circle_filled(c, 3.5, pal().hot); }
    text(ui, pos2(q.left() + 38.0, q.top() + 15.0), Align2::LEFT_CENTER, name, bold(12.0), pal().ink, q.width() - 50.0); text(ui, pos2(q.left() + 38.0, q.top() + 32.0), Align2::LEFT_CENTER, about, font(11.0), pal().dim, q.width() - 50.0); x.clicked()
}

impl App {
    pub fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings { if self.x.wiz.is_some() { self.stop_learning(""); } return; }
        if self.x.tab != 2 { self.x.learn_key = None; } let mut open = true; let size = vec2(880.0, 600.0_f32.min(ctx.content_rect().height() - 24.0));
        egui::Window::new("Configuración").title_bar(false).resizable(false).fixed_size(size).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().line)).corner_radius(10.0).shadow(egui::Shadow { offset: [0, 10], blur: 40, spread: 4, color: Color32::from_black_alpha(150) })).show(ctx, |ui| {
            let (q, _) = ui.allocate_exact_size(size, Sense::hover()); let side = r(q.left() + 1.0, q.top() + 1.0, 189.0, q.height() - 2.0); ui.painter().rect_filled(side, CornerRadius { nw: 9, sw: 9, ne: 0, se: 0 }, pal().bg); ui.painter().vline(side.right(), side.y_range(), Stroke::new(1.0, pal().line));
            text(ui, pos2(side.left() + 18.0, side.top() + 28.0), Align2::LEFT_CENTER, "Configuración", bold(15.0), pal().ink, 160.0); let mut y = side.top() + 50.0;
            for (head, i, icon, name, _) in TABS { if !head.is_empty() { y += 10.0; text(ui, pos2(side.left() + 18.0, y + 8.0), Align2::LEFT_CENTER, head, bold(10.0), pal().dim, 150.0); y += 22.0; } let on = self.x.tab == i; let b = r(side.left() + 8.0, y, side.width() - 16.0, 32.0);
                if button_as(ui, b, ("seccion", i), "", Look { fill: if on { mix(pal().bg, pal().ink, 0.12) } else { Color32::TRANSPARENT }, ..flat() }, "").clicked() && !on { self.x.tab = i; if i == 0 { self.devices = output::devices(); } if i != 1 && self.x.wiz.is_some() { self.stop_learning(""); } }
                if on { ui.painter().rect_filled(r(b.left(), b.top() + 8.0, 3.0, 16.0), 1.5, pal().hot); } glyph(ui, icon, pos2(b.left() + 20.0, b.center().y), if on { pal().hot } else { pal().dim }); text(ui, pos2(b.left() + 38.0, b.center().y), Align2::LEFT_CENTER, name, if on { bold(12.5) } else { font(12.5) }, pal().ink, 120.0); y += 34.0; }
            let t = TABS.iter().find(|t| t.1 == self.x.tab).unwrap_or(&TABS[0]); let x0 = side.right() + 24.0; text(ui, pos2(x0, q.top() + 28.0), Align2::LEFT_CENTER, t.3, bold(17.0), pal().ink, 400.0); text(ui, pos2(x0, q.top() + 50.0), Align2::LEFT_CENTER, t.4, font(12.0), pal().dim, 560.0);
            let c = r(q.right() - 44.0, q.top() + 16.0, 28.0, 28.0); if button_as(ui, c, "cerrar", "", Look { fill: Color32::TRANSPARENT, ..flat() }, "Cerrar (Esc)").clicked() { open = false; } glyph(ui, Icon::Cross, c.center(), pal().ink);
            let body = Rect::from_min_max(pos2(x0, q.top() + 76.0), pos2(q.right() - 22.0, q.bottom() - 16.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body).id_salt(("cuerpo", self.x.tab)), |ui| { ui.set_clip_rect(body.expand(3.0)); let s = ui.style_mut(); s.spacing.interact_size.y = 28.0; s.spacing.button_padding = vec2(12.0, 5.0); s.spacing.item_spacing.y = 6.0; for f in s.text_styles.values_mut() { f.size = f.size.max(12.0); }
                match self.x.tab { 1 => self.controller_tab(ui), 2 => self.keys_tab(ui), 3 => self.phone_tab(ui), 4 => self.agenda_body(ui), 5 => self.shop_tab(ui), i => { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| { ui.set_width(ui.available_width() - 6.0); match i { 0 => self.audio_tab(ui), 6 => self.look_tab(ui), 7 => self.view_tab(ui), _ => self.general_tab(ui) } }); } } });
        }); if !open { self.settings = false; if self.x.wiz.is_some() { self.stop_learning(""); } }
    }
    fn general_tab(&mut self, ui: &mut Ui) {
        group(ui, "Perfil", |ui| row(ui, "Nombre de DJ", "Se muestra arriba, junto al logo, y en el nombre de tus grabaciones.", 240.0, |ui| if ui.add(TextEdit::singleline(&mut self.store.dj).desired_width(224.0).margin(egui::Margin::symmetric(10, 6)).hint_text("Tu nombre").char_limit(40)).changed() { self.touch(); }));
        group(ui, "Tu música", |ui| { let mut l: Vec<(&str, usize)> = vec![("Canciones", self.store.tracks.len()), ("Listas", self.store.lists.len()), ("Carpetas fijadas", self.store.pins.len())]; let n = l.len(); for (i, (s, v)) in l.drain(..).enumerate() { row(ui, s, "", 100.0, |ui| { ui.label(v.to_string()); }); if i + 1 < n { rule(ui); } } });
        group(ui, "Acerca de", |ui| { row(ui, "404 Hz", &format!("Creado por {}", hello::AUTHOR), 100.0, |ui| { ui.weak(env!("CARGO_PKG_VERSION")); }); ui.add_space(4.0); let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover()); self.links(ui, q, false); rule(ui); row(ui, "Bienvenida", "Se muestra al abrir la app.", 60.0, |ui| if switch(ui, !self.store.no_hello, "Bienvenida al abrir") { self.store.no_hello ^= true; self.touch(); }); rule(ui); row(ui, "Datos guardados", &Store::file().display().to_string(), 90.0, |ui| if ui.button("Copiar").clicked() { ui.ctx().copy_text(Store::file().display().to_string()); self.status = "Ruta copiada".into(); }); });
    }
    fn audio_tab(&mut self, ui: &mut Ui) {
        let mut again = false; let state = match &self.out { Some(o) => format!("Sonando a {:.0} Hz por {} canales", o.sr, o.channels), None => "Sin salida de sonido".into() };
        group(ui, "Salida", |ui| { let cur = self.store.device.clone(); row(ui, "Tarjeta de sonido", &state, 330.0, |ui| { if ui.button("Buscar").on_hover_text("Buscar tarjetas recién conectadas").clicked() { self.devices = output::devices(); }
            egui::ComboBox::from_id_salt("salida").width(230.0).truncate().selected_text(cur.clone().unwrap_or("La del sistema".into())).show_ui(ui, |ui| { if ui.selectable_label(cur.is_none(), "La del sistema").clicked() { self.store.device = None; again = true; } for d in self.devices.clone() { if ui.selectable_label(cur.as_ref() == Some(&d), &d).clicked() { self.store.device = Some(d); again = true; } } }); });
            if let Some(o) = &self.out && o.latency_ms > 0.0 { rule(ui); row(ui, "Tamaño de bloque", "Cuanto menor, antes responde al tocar.", 100.0, |ui| { ui.label(format!("{:.1} ms", o.latency_ms)); }); } });
        group(ui, "Audífonos", |ui| for (i, (s, d)) in [("Sin audífonos", "Todo sale por la misma salida"), ("Controlador o tarjeta de 4 canales", "Master por 1 y 2, audífonos por 3 y 4"), ("Cable partido", "Master a la izquierda, audífonos a la derecha")].iter().enumerate() { if choice(ui, s, self.mode.load(Relaxed) == i as u8, s, d) && self.mode.load(Relaxed) != i as u8 { self.mode.store(i as u8, Relaxed); self.store.cue_mode = i as u8; again = true; } });
        ui.colored_label(pal().hot, "Cambiar la salida o los audífonos detiene la música y vacía los platos."); if again { self.touch(); self.reopen(); }
    }
    fn view_tab(&mut self, ui: &mut Ui) {
        let v = self.store.view % 3; group(ui, "", |ui| { let n = VIEWS.map(|v| v.0); row(ui, "Vista", "Cada una recuerda sus propios paneles.", 300.0, |ui| if let Some(i) = segments(ui, "vistas", &n, v, 94.0) { self.store.view = i; self.touch(); }); });
        group(ui, "Paneles visibles", |ui| for (i, (bit, s)) in side::PARTS.iter().enumerate() { if i > 0 { rule(ui); } row(ui, s, "", 60.0, |ui| if switch(ui, self.store.off[v] & bit == 0, s) { self.store.off[v] ^= bit; self.touch(); }); });
        group(ui, "Ondas", |ui| { row(ui, "Estilo", "", 300.0, |ui| if let Some(i) = segments(ui, "estilo", &panels::WAVE_STYLES, self.store.wave as usize % 3, 94.0) { self.store.wave = i as u8; self.touch(); }); rule(ui); let cur = [1, 0, 2].iter().position(|h| *h == self.store.wave_h).unwrap_or(1); row(ui, "Altura", "", 300.0, |ui| if let Some(i) = segments(ui, "altura", &["Bajas", "Normales", "Altas"], cur, 94.0) { self.store.wave_h = [1, 0, 2][i]; self.touch(); }); });
        if ui.button("Restablecer vista").clicked() { self.store.off[v] = VIEWS[v].1; (self.store.wave, self.store.wave_h) = (0, 0); self.touch(); }
    }
    fn look_tab(&mut self, ui: &mut Ui) {
        let mut ch = false; group(ui, "Tema", |ui| { ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(10.0, 10.0); for (i, (n, _, c)) in THEMES.iter().enumerate() { if i > 0 && self.store.theme != i && !self.store.got.contains(&format!("tema.{n}")) { continue; } let (q, _) = ui.allocate_exact_size(vec2(138.0, 78.0), Sense::hover()); let on = self.store.theme == i; let x = button_as(ui, q, ("tema", i), "", if on { Look { edge: pal().hot, ..hollow() } } else { hollow() }, ""); let w = (q.width() - 16.0) / c.len() as f32; for (k, c) in c.iter().enumerate() { ui.painter().rect_filled(r(q.left() + 8.0 + k as f32 * w, q.top() + 8.0, w, 40.0), 0.0, Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, *c as u8)); } text(ui, pos2(q.left() + 10.0, q.bottom() - 15.0), Align2::LEFT_CENTER, n, if on { bold(11.5) } else { font(11.5) }, if on { pal().hot } else { pal().ink }, 120.0); if x.clicked() { self.store.theme = i; self.store.own = [None; 4]; ch = true; } } }); ui.add_space(6.0); if ui.button("Más temas en la Tienda").clicked() { self.x.tab = 5; } });
        let p = pal(); group(ui, "Tus colores", |ui| for (i, (s, d, c)) in [("Plato A", "", p.col[0]), ("Plato B", "", p.col[1]), ("Realce", "Avisos y lo que está seleccionado", p.hot), ("Fondo", "Siempre oscuro, para que se lea en cabina", p.bg)].iter().enumerate() { if i > 0 { rule(ui); } row(ui, s, d, 150.0, |ui| { ui.spacing_mut().interact_size.x = 54.0; let mut v = self.store.own[i].unwrap_or([c.r(), c.g(), c.b()]); if ui.color_edit_button_srgb(&mut v).changed() { self.store.own[i] = Some(v); ch = true; } if self.store.own[i].is_some() && ui.button("Quitar").clicked() { self.store.own[i] = None; ch = true; } }); });
        if ui.add_enabled(self.store.own.iter().any(|c| c.is_some()), egui::Button::new("Restablecer colores")).clicked() { self.store.own = [None; 4]; ch = true; } if ch { set_look(ui.ctx(), self.store.theme, &self.store.own); self.touch(); }
    }
}
