//! Controles dibujados a mano: perillas, faders, botones y medidores de cuadros.
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// Colores en uso. Cambian con el tema y con los que elija cada uno.
#[derive(Clone, Copy, PartialEq)]
pub struct Pal { pub bg: Color32, pub panel: Color32, pub well: Color32, pub line: Color32, pub ink: Color32, pub dim: Color32, pub key: Color32, pub hot: Color32, pub col: [Color32; 2] }
const fn hex(c: u32) -> Color32 { Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }
thread_local! { static PAL: std::cell::Cell<Pal> = const { std::cell::Cell::new(Pal { bg: hex(0x171619), panel: hex(0x222125), well: hex(0x111013), line: hex(0x423e44), ink: hex(0xf4efe9), dim: hex(0xb3aab4), key: hex(0x39383d), hot: hex(0xf0c95a), col: [hex(0xff9577), hex(0x8bd8bd)] }) } }
pub fn pal() -> Pal { PAL.get() }
pub const THEMES: [(&str, &str, [u32; 5]); 4] = [("Grafito", "Grafito con acentos coral y menta", [0x171619, 0x222125, 0x111013, 0xff9577, 0x8bd8bd]), ("Puerto", "Azul marino, boya amarilla y rojo casco", [0x16232f, 0x20313f, 0x0e1822, 0xf2c14e, 0xf0716b]), ("Monte", "Verde hondo con lila y musgo", [0x1c2621, 0x28352e, 0x121a16, 0xc5a3f2, 0xb5d66b]), ("Barro", "Tierra cocida, cielo y arena", [0x2c201c, 0x3a2c26, 0x1d1411, 0x8cc6ee, 0xf0b37a])];
fn lum(c: Color32) -> f32 { [(c.r(), 0.2126), (c.g(), 0.7152), (c.b(), 0.0722)].iter().map(|(v, k)| (*v as f32 / 255.0).powf(2.2) * k).sum() }
/// Aclara un color lo justo para que se vea sobre el fondo.
pub fn readable(mut c: Color32) -> Color32 { while lum(c) < 0.12 { c = mix(c, Color32::WHITE, 0.08); } c }
/// `own`: plato A, plato B, realce y fondo. Los fondos se oscurecen y los realces se aclaran lo justo para que se lea.
pub fn set_look(ctx: &egui::Context, theme: usize, own: &[Option<[u8; 3]>; 4]) {
    let t = THEMES[theme % 4].2.map(hex); let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]); let light = |c| { let mut c = rgb(c); while lum(c) < 0.2 { c = mix(c, Color32::WHITE, 0.08); } c }; let dark = |c| { let mut c = rgb(c); while lum(c) > 0.06 { c = mix(c, Color32::BLACK, 0.08); } c };
    let (bg, panel, well) = own[3].map_or((t[0], t[1], t[2]), |c| { let b = dark(c); (b, mix(b, Color32::WHITE, 0.06), mix(b, Color32::BLACK, 0.3)) });
    let p = Pal { bg, panel, well, line: mix(panel, Color32::WHITE, 0.14), key: mix(panel, Color32::WHITE, 0.105), hot: own[2].map_or(hex(0xf0c95a), light), col: [own[0].map_or(t[3], light), own[1].map_or(t[4], light)], ..pal() }; PAL.set(p);
    ctx.all_styles_mut(|s| { let v = &mut s.visuals; v.panel_fill = p.bg; v.window_fill = p.panel; v.window_stroke = Stroke::new(1.0, p.line); v.extreme_bg_color = p.well; v.override_text_color = Some(p.ink); for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] { w.weak_bg_fill = p.well; w.bg_fill = p.well; w.bg_stroke = Stroke::new(1.0, p.line); w.corner_radius = 4.into(); w.expansion = 0.0; } v.widgets.hovered.weak_bg_fill = mix(p.well, p.ink, 0.1); v.selection.bg_fill = mix(p.col[0], p.well, 0.45);
        s.spacing.interact_size.y = 22.0; s.spacing.button_padding = egui::vec2(8.0, 3.0); for (k, f) in s.text_styles.iter_mut() { f.size = if *k == egui::TextStyle::Heading { 13.5 } else { 11.5 }; } });
}
/// Más colores para las carpetas, además de los de los cues.
const TINTS: [u32; 24] = [0xf36d6d, 0xf4d67b, 0xb8f47b, 0x7bf499, 0x7bf4f4, 0x7b99f4, 0xb87bf4, 0xf47bd6, 0xd21e1e, 0xdfaf20, 0x80df20, 0x20df50, 0x20dfdf, 0x2050df, 0x7f20df, 0xdf20af, 0x872222, 0x937725, 0x5c9325, 0x259340, 0x259393, 0x254093, 0x5c2593, 0x932577];
pub const TINT_COUNT: usize = CUES.len() + TINTS.len();
const FREE: usize = 1 << 24;
/// Color guardado de una carpeta: un número de la paleta, o uno elegido a mano.
pub fn tint(i: usize) -> Color32 { let c = if i >= FREE { (i - FREE) as u32 } else if i < CUES.len() { return CUES[i]; } else { TINTS[(i - CUES.len()) % TINTS.len()] }; Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }
pub fn free_tint(c: Color32) -> usize { FREE | (c.r() as usize) << 16 | (c.g() as usize) << 8 | c.b() as usize }
pub const CUES: [Color32; 8] = [Color32::from_rgb(0xf0, 0xc9, 0x5a), Color32::from_rgb(0xe8, 0x7a, 0x9f), Color32::from_rgb(0x8f, 0xb8, 0xf0), Color32::from_rgb(0xa8, 0xd4, 0x6f), Color32::from_rgb(0xc7, 0x9b, 0xf0), Color32::from_rgb(0xf2, 0x9a, 0x5b), Color32::from_rgb(0x6f, 0xd3, 0xd6), Color32::from_rgb(0xe6, 0xe0, 0xd8)];
pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 { let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k) as u8; Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b())) }
pub fn r(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect::from_min_size(pos2(x, y), vec2(w, h)) }
pub fn font(s: f32) -> FontId { FontId::proportional(s) }
pub fn mono(s: f32) -> FontId { FontId::monospace(s) }
pub fn bold(s: f32) -> FontId { FontId::new(s, egui::FontFamily::Name("negrita".into())) }

pub fn panel(ui: &Ui, q: Rect, edge: Option<Color32>) { let p = ui.painter(); p.rect(q, 7.0, pal().panel, Stroke::new(1.0, pal().line), StrokeKind::Inside); if let Some(c) = edge { p.rect_filled(Rect::from_min_size(q.min, vec2(q.width(), 3.0)), CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 }, c); } }
/// Escribe en una línea, recortando con puntos suspensivos si no cabe.
pub fn text(ui: &Ui, at: Pos2, a: Align2, s: &str, f: FontId, c: Color32, max: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), f, c); job.wrap = egui::text::TextWrapping::truncate_at_width(max.max(8.0)); let g = ui.painter().layout_job(job); let q = a.anchor_size(at, g.size()); ui.painter().galley(q.min, g, c); q
}
/// Línea por en medio de las letras: la canción ya se puso.
pub fn strike(ui: &Ui, q: Rect, c: Color32) { if q.width() > 0.0 { ui.painter().hline(q.left() - 1.0..=q.right() + 1.0, middle(ui, q.center().y + 0.5), Stroke::new(1.4, c)); } }
/// Triángulo dibujado: la fuente no trae estas flechas. 0 = derecha, 1 = abajo, 2 = arriba.
pub fn tri(ui: &Ui, c: Pos2, s: f32, dir: u8, col: Color32) { let v = match dir { 0 => [vec2(-0.7, -1.0), vec2(0.9, 0.0), vec2(-0.7, 1.0)], 1 => [vec2(-1.0, -0.7), vec2(1.0, -0.7), vec2(0.0, 0.9)], _ => [vec2(-1.0, 0.7), vec2(0.0, -0.9), vec2(1.0, 0.7)] }; ui.painter().add(Shape::convex_polygon(v.iter().map(|d| c + *d * s).collect(), col, Stroke::NONE)); }
/// Aspecto de un botón: relleno, borde, letra.
#[derive(Clone, Copy)]
pub struct Look { pub fill: Color32, pub edge: Color32, pub ink: Color32, pub font: f32, pub strong: bool }
pub fn flat() -> Look { Look { fill: pal().key, edge: Color32::TRANSPARENT, ink: pal().ink, font: 11.0, strong: false } }
pub fn hollow() -> Look { Look { fill: pal().well, edge: pal().line, ink: pal().ink, font: 11.0, strong: false } }
pub fn button_as(ui: &mut Ui, q: Rect, id: impl std::hash::Hash + std::fmt::Debug, s: &str, l: Look, tip: &str) -> Response {
    let x = ui.interact(q, ui.scope_id().with(id), Sense::click_and_drag()); let c = if x.is_pointer_button_down_on() { mix(l.fill, pal().well, 0.25) } else if x.hovered() { mix(l.fill, pal().ink, 0.14) } else { l.fill };
    ui.painter().rect(q, 4.0, c, Stroke::new(1.0, l.edge), StrokeKind::Inside); text(ui, q.center(), Align2::CENTER_CENTER, s, if l.strong { bold(l.font) } else { font(l.font) }, l.ink, q.width() - 4.0); if tip.is_empty() { x } else { x.on_hover_text(tip) }
}
pub fn button(ui: &mut Ui, q: Rect, id: impl std::hash::Hash + std::fmt::Debug, s: &str, on: Option<Color32>, tip: &str) -> Response { button_as(ui, q, id, s, on.map_or(flat(), |c| Look { fill: c, ink: pal().well, strong: true, ..flat() }), tip) }
fn arc(ui: &Ui, c: Pos2, rad: f32, a0: f32, a1: f32, w: f32, col: Color32) { if (a1 - a0).abs() < 1e-3 { return; } let n = ((a1 - a0).abs() / 0.12).ceil() as usize + 1; ui.painter().add(Shape::line((0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; c + vec2(a.cos(), a.sin()) * rad }).collect(), Stroke::new(w, col))); }
/// Doble clic vuelve al centro; Mayús ajusta fino; la rueda también vale.
fn nudge(ui: &Ui, x: &Response, v: &mut f32, axis: Vec2, home: f32) -> bool {
    let old = *v; let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 }; let d = x.drag_delta(); *v += (d.x * axis.x + d.y * axis.y) * fine;
    if x.hovered() { let w = ui.input(|i| i.smooth_scroll_delta().y); *v += w * 0.0012 * fine; } if x.double_clicked() { *v = home; } *v = v.clamp(0.0, 1.0); *v != old
}
pub fn knob(ui: &mut Ui, c: Pos2, rad: f32, id: impl std::hash::Hash + std::fmt::Debug, label: &str, v: &mut f32, home: f32, col: Color32) -> bool {
    let q = Rect::from_center_size(c, Vec2::splat(rad * 2.3)); let x = ui.interact(q, ui.scope_id().with(id), Sense::click_and_drag()); let ch = nudge(ui, &x, v, vec2(0.0, -0.006), home); let (a0, sweep) = (0.75 * PI, 1.5 * PI);
    arc(ui, c, rad, a0, a0 + sweep, 3.0, pal().well); arc(ui, c, rad, a0, a0 + sweep * *v, 3.0, col); ui.painter().circle_filled(c, rad * 0.72, if x.hovered() { mix(pal().key, pal().ink, 0.12) } else { pal().key });
    let a = a0 + sweep * *v; let d = vec2(a.cos(), a.sin()); ui.painter().line_segment([c + d * rad * 0.2, c + d * rad * 0.68], Stroke::new(2.0, pal().ink)); if !label.is_empty() { text(ui, c + vec2(0.0, rad + 9.0), Align2::CENTER_CENTER, label, font(9.5), pal().dim, 80.0); } ch
}
pub fn fader(ui: &mut Ui, q: Rect, id: impl std::hash::Hash + std::fmt::Debug, v: &mut f32, home: f32, down: bool) -> bool {
    let up = q.height() > q.width(); let x = ui.interact(q, ui.scope_id().with(id), Sense::click_and_drag()); let p = ui.painter(); let len = if up { q.height() } else { q.width() } - 14.0; let ax = if up { vec2(0.0, if down { 1.0 } else { -1.0 } / len) } else { vec2(1.0 / len, 0.0) }; let ch = nudge(ui, &x, v, ax, home);
    let track = if up { Rect::from_center_size(q.center(), vec2(5.0, q.height())) } else { Rect::from_center_size(q.center(), vec2(q.width(), 5.0)) }; p.rect_filled(track, 2.0, pal().well);
    let k = if up && !down { 1.0 - *v } else { *v }; let c = if up { pos2(q.center().x, q.top() + 7.0 + len * k) } else { pos2(q.left() + 7.0 + len * k, q.center().y) }; let cap = Rect::from_center_size(c, if up { if q.width() >= 36.0 && down { vec2(q.width(), 18.0) } else { vec2(q.width().min(28.0), 14.0) } } else { vec2(16.0, q.height().min(22.0)) });
    p.rect_filled(cap, 3.0, if x.hovered() || x.dragged() { mix(pal().dim, pal().ink, 0.3) } else { Color32::from_rgb(0x86, 0x82, 0x88) }); if up { p.hline(cap.x_range(), c.y, Stroke::new(2.0, pal().ink)); } else { p.vline(c.x, cap.y_range(), Stroke::new(2.0, pal().ink)); } ch
}
/// Volumen en cuadros: verde, amarillo cerca del tope y rojo al saturar.
pub fn meter(ui: &Ui, q: Rect, level: f64) {
    let up = q.height() > q.width(); let long = if up { q.height() } else { q.width() }; let n = ((long + 2.0) / 9.0).round().max(6.0) as usize; let step = (long + 2.0) / n as f32; let on = ((1.0 + 20.0 * (level + 1e-5).log10() / 42.0).clamp(0.0, 1.0) * n as f64).round() as usize;
    for i in 0..n { let c = if i + 1 >= n { Color32::from_rgb(0xe8, 0x50, 0x5b) } else if i as f32 >= n as f32 * 0.8 { pal().hot } else { Color32::from_rgb(0xa8, 0xd4, 0x6f) }; let c = if i < on { c } else { mix(pal().panel, c, 0.17) }; let a = i as f32 * step; ui.painter().rect_filled(if up { r(q.left(), q.bottom() - a - step + 2.0, q.width(), step - 2.0) } else { r(q.left() + a, q.top(), step - 2.0, q.height()) }, 1.0, c); }
}
/// Cada cuántos tempos va una marca ancha en las ondas: ancha, delgada, delgada, ancha. Solo es dibujo; loops y sync siguen contando de cuatro en cuatro.
pub const WIDE: i64 = 3;
/// Centro de un píxel de la pantalla. Las líneas de ancho impar puestas ahí quedan centradas de verdad.
pub fn middle(ui: &Ui, v: f32) -> f32 { let k = ui.pixels_per_point(); ((v * k).floor() + 0.5) / k }
/// Disco: arco de avance, aguja que gira a 33⅓ rpm y pulso del compás en el centro.
pub fn jog(ui: &Ui, c: Pos2, rad: f32, loaded: bool, part: f32, secs: f64, beat: Option<usize>, held: bool, col: Color32) {
    let p = ui.painter(); p.circle_filled(c, rad * 0.98, mix(pal().panel, Color32::WHITE, 0.05)); p.circle(c, rad * 0.86, mix(pal().well, pal().panel, 0.35), Stroke::new(1.0, mix(pal().panel, Color32::WHITE, 0.16))); let off = mix(pal().panel, Color32::WHITE, 0.25); let main = if loaded { col } else { off };
    if part > 0.0 { arc(ui, c, rad * 0.92, -TAU / 4.0, -TAU / 4.0 + TAU * part, rad * 0.05, col); } for i in 0..4 { let a = -TAU / 4.0 + i as f32 * TAU / 4.0; arc(ui, c, rad * 0.2, a + 0.16, a + TAU / 4.0 - 0.16, rad * 0.075, if beat == Some(i) { pal().ink } else { main }); } p.circle_filled(c, rad * 0.075, main);
    let a = (secs / 1.8).fract() as f32 * TAU - TAU / 4.0; let d = vec2(a.cos(), a.sin()); p.line_segment([c + d * rad * 0.36, c + d * rad * 0.76], Stroke::new(rad * 0.07, if held { pal().ink } else { main }));
}
pub fn id(s: impl std::hash::Hash + std::fmt::Debug) -> Id { Id::unique(s) }

/// Punto CUE: línea entera con un triángulo abajo. Los hot cues llevan su cuadro arriba, así se distinguen aunque coincidan.
pub fn cue_line(m: &mut Mesh, x: f32, q: Rect, s: f32) {
    if x < q.left() - s || x > q.right() + s { return; } let k = pal().hot; m.add_colored_rect(Rect::from_min_max(pos2(x - 1.0, q.top()), pos2(x + 1.0, q.bottom())), k);
    let n = m.vertices.len() as u32; for p in [pos2(x - s, q.bottom()), pos2(x + s, q.bottom()), pos2(x, q.bottom() - s * 1.4)] { m.colored_vertex(p, k); } m.add_triangle(n, n + 1, n + 2);
}
/// Iconos del buscador, dibujados con líneas para que se vean nítidos a cualquier tamaño.
#[derive(Clone, Copy, PartialEq)]
pub enum Icon { Flask, Find, Cross, Note, Clock, Match, List, Plus, Import, Folder, Film, Screen, Home, Disk, Pin, Phones, Gear, Mobile, Calendar, Rec, Stop, Chip, Sliders, Keys, Drop, Bag }
impl Icon { pub fn color(self) -> Color32 { let p = pal(); let c = match self { Icon::Note => p.col[0], Icon::Clock | Icon::Find | Icon::Folder => p.hot, Icon::Match | Icon::List | Icon::Plus | Icon::Import => p.col[1], _ => p.ink }; mix(p.panel, c, 0.85) } }
pub fn glyph(ui: &Ui, i: Icon, c: Pos2, k: Color32) {
    let p = ui.painter(); let s = Stroke::new(1.4, k); let at = |x: f32, y: f32| c + vec2(x, y); let l = |v: &[(f32, f32)]| for w in v.windows(2) { p.line_segment([at(w[0].0, w[0].1), at(w[1].0, w[1].1)], s); }; let b = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w, h));
    match i {
        Icon::Find => { p.circle_stroke(at(-1.0, -1.0), 4.0, s); p.line_segment([at(2.0, 2.0), at(5.5, 5.5)], Stroke::new(2.0, k)); }
        Icon::Cross => { l(&[(-3.5, -3.5), (3.5, 3.5)]); l(&[(-3.5, 3.5), (3.5, -3.5)]); }
        Icon::Note => { p.circle_filled(at(-2.8, 3.8), 2.2, k); p.circle_filled(at(3.4, 2.8), 2.2, k); l(&[(-1.2, 3.8), (-1.2, -4.0)]); l(&[(5.0, 2.8), (5.0, -5.0)]); p.line_segment([at(-1.2, -3.6), at(5.0, -4.6)], Stroke::new(2.4, k)); }
        Icon::Clock => { p.circle_stroke(c, 5.2, s); l(&[(0.0, -3.0), (0.0, 0.0), (2.4, 1.4)]); }
        Icon::Match => { p.circle_stroke(at(-2.4, 0.0), 3.7, s); p.circle_stroke(at(2.4, 0.0), 3.7, s); }
        Icon::List => for y in [-4.0, 0.0, 4.0] { p.circle_filled(at(-4.8, y), 1.1, k); l(&[(-2.0, y), (5.5, y)]); },
        Icon::Plus => { l(&[(-4.5, 0.0), (4.5, 0.0)]); l(&[(0.0, -4.5), (0.0, 4.5)]); }
        Icon::Import => { l(&[(0.0, -5.0), (0.0, 1.8)]); l(&[(-3.0, -1.0), (0.0, 2.0), (3.0, -1.0)]); l(&[(-5.0, 2.5), (-5.0, 5.0), (5.0, 5.0), (5.0, 2.5)]); }
        Icon::Folder => { p.rect_filled(b(-5.5, -4.5, 5.0, 3.0), 1.0, k); p.rect_filled(b(-5.5, -3.0, 11.0, 7.8), 1.0, k); }
        Icon::Film => { p.rect_stroke(b(-5.5, -4.5, 11.0, 9.0), 1.0, s, StrokeKind::Middle); p.add(Shape::convex_polygon(vec![at(-1.5, -2.4), at(2.6, 0.0), at(-1.5, 2.4)], k, Stroke::NONE)); }
        Icon::Screen => { p.rect_stroke(b(-5.5, -5.0, 11.0, 7.5), 1.0, s, StrokeKind::Middle); l(&[(0.0, 2.5), (0.0, 5.0)]); l(&[(-3.0, 5.0), (3.0, 5.0)]); }
        Icon::Home => { l(&[(-6.0, 0.0), (0.0, -5.2), (6.0, 0.0)]); l(&[(-4.0, -1.0), (-4.0, 5.0), (4.0, 5.0), (4.0, -1.0)]); }
        Icon::Sliders => for (x, y) in [(-5.0, 2.5), (0.0, -3.0), (5.0, 1.0)] { l(&[(x, -6.5), (x, 6.5)]); p.rect_filled(b(x - 2.3, y - 1.5, 4.6, 3.0), 1.0, k); },
        Icon::Keys => { p.rect_stroke(b(-7.5, -5.0, 15.0, 10.0), 1.5, s, StrokeKind::Middle); for x in [-4.5, -1.5, 1.5, 4.5] { p.circle_filled(at(x, -1.8), 0.9, k); } l(&[(-3.5, 2.0), (3.5, 2.0)]); }
        Icon::Drop => { let mut v = vec![at(0.0, -7.0)]; v.extend((0..=12).map(|i| { let a = -0.35 + (PI + 0.7) * i as f32 / 12.0; at(a.cos() * 5.0, 2.0 + a.sin() * 5.0) })); p.add(Shape::closed_line(v, s)); }
        Icon::Bag => { p.rect_stroke(b(-6.0, -3.0, 12.0, 9.5), 1.5, s, StrokeKind::Middle); l(&[(-3.0, -3.0), (-3.0, -5.0), (-1.5, -6.8), (1.5, -6.8), (3.0, -5.0), (3.0, -3.0)]); }
        Icon::Phones => { let v: Vec<Pos2> = (0..=16).map(|i| { let a = PI + PI * i as f32 / 16.0; at(a.cos() * 6.0, a.sin() * 6.0 + 0.5) }).collect(); p.add(Shape::line(v, Stroke::new(1.6, k))); p.rect_filled(b(-7.2, 0.0, 3.6, 6.0), 1.2, k); p.rect_filled(b(3.6, 0.0, 3.6, 6.0), 1.2, k); }
        // Matraz de laboratorio: aquí se prueba.
        Icon::Flask => { l(&[(-2.0, -6.5), (-2.0, -1.5), (-6.0, 5.0), (-5.0, 6.5), (5.0, 6.5), (6.0, 5.0), (2.0, -1.5), (2.0, -6.5)]); l(&[(-3.6, -6.8), (3.6, -6.8)]); p.add(Shape::convex_polygon(vec![at(-3.6, 1.8), at(3.6, 1.8), at(5.2, 4.8), at(4.5, 5.8), at(-4.5, 5.8), at(-5.2, 4.8)], k, Stroke::NONE)); }
        Icon::Gear => { for i in 0..8 { let a = TAU * i as f32 / 8.0; p.line_segment([at(a.cos() * 4.6, a.sin() * 4.6), at(a.cos() * 7.0, a.sin() * 7.0)], Stroke::new(2.6, k)); } p.circle_stroke(c, 4.0, Stroke::new(2.2, k)); }
        Icon::Mobile => { p.rect_stroke(b(-4.0, -7.0, 8.0, 14.0), 1.8, s, StrokeKind::Middle); l(&[(-1.3, 4.6), (1.3, 4.6)]); }
        Icon::Calendar => { p.rect_stroke(b(-6.5, -5.0, 13.0, 11.5), 1.5, s, StrokeKind::Middle); l(&[(-6.5, -1.5), (6.5, -1.5)]); l(&[(-3.2, -7.0), (-3.2, -4.0)]); l(&[(3.2, -7.0), (3.2, -4.0)]); for x in [-3.2, 0.0, 3.2] { p.circle_filled(at(x, 2.3), 1.0, k); } }
        Icon::Rec => { p.circle_filled(c, 5.5, k); }
        Icon::Stop => { p.rect_filled(b(-4.0, -4.0, 8.0, 8.0), 1.0, k); }
        Icon::Chip => { p.rect_stroke(b(-4.0, -4.0, 8.0, 8.0), 1.0, s, StrokeKind::Middle); for v in [-2.0, 2.0] { l(&[(v, -6.5), (v, -4.0)]); l(&[(v, 4.0), (v, 6.5)]); l(&[(-6.5, v), (-4.0, v)]); l(&[(4.0, v), (6.5, v)]); } }
        Icon::Pin => { p.rect_filled(b(-3.0, -5.5, 6.0, 1.8), 0.5, k); p.rect_filled(b(-2.0, -4.0, 4.0, 4.5), 0.0, k); p.rect_filled(b(-4.0, 0.0, 8.0, 1.8), 0.5, k); l(&[(0.0, 1.5), (0.0, 6.0)]); }
        Icon::Disk => { p.rect_stroke(b(-5.5, -3.5, 11.0, 7.0), 1.5, s, StrokeKind::Middle); p.circle_filled(at(3.0, 1.0), 1.2, k); l(&[(-3.5, 1.0), (0.0, 1.0)]); }
    }
}
/// Botón de icono de la barra de arriba; `on` lo rellena cuando está activo.
pub fn tool(ui: &mut Ui, q: Rect, id: &str, i: Icon, on: Option<Color32>, tip: &str) -> Response { let x = button_as(ui, q, id, "", on.map_or(hollow(), |c| Look { fill: c, ..hollow() }), tip); glyph(ui, i, q.center(), if on.is_some() { pal().well } else { pal().ink }); x }
/// Recién pulsado, aunque el clic sea tan corto que empiece y acabe entre dos imágenes.
pub fn hit(ui: &Ui, x: &Response) -> bool { x.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) }
