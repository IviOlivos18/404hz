//! Bienvenida al abrir la app: quién la hizo, sus redes y tu nombre de DJ.
use super::*;
pub const AUTHOR: &str = "Ivi Olivos";
/// Red, usuario y enlace. Cada línea nueva aparece sola en la bienvenida y en Configuración › General.
pub const LINKS: &[(&str, &str, &str)] = &[("Instagram", "Ivi Olivos", "https://www.instagram.com/explore/search/keyword/?q=Ivi%20Olivos"), ("GitHub", "IviOlivos18", "https://github.com/IviOlivos18")];

/// Abre un enlace en el navegador del sistema.
fn open(url: &str) { let (bin, args): (&str, &[&str]) = if cfg!(windows) { ("rundll32", &["url.dll,FileProtocolHandler"]) } else if cfg!(target_os = "macos") { ("open", &[]) } else { ("xdg-open", &[]) }; if let Ok(mut c) = std::process::Command::new(bin).args(args).arg(url).spawn() { std::thread::spawn(move || c.wait()); } }

impl App {
    pub fn links(&mut self, ui: &mut Ui, area: Rect, center: bool) {
        let w = 176.0; let n = LINKS.len() as f32; let all = n * w + (n - 1.0) * 10.0; let mut x = if center { area.center().x - all / 2.0 } else { area.left() };
        for (net, user, url) in LINKS { let b = r(x, area.top(), w, 42.0); if button_as(ui, b, ("red", *net), "", hollow(), url).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { open(url); }
            text(ui, pos2(b.left() + 14.0, b.top() + 14.0), Align2::LEFT_CENTER, net, font(10.0), pal().dim, w - 44.0); text(ui, pos2(b.left() + 14.0, b.top() + 28.0), Align2::LEFT_CENTER, user, bold(12.0), pal().ink, w - 44.0);
            let c = pos2(b.right() - 18.0, b.center().y); let s = Stroke::new(1.6, pal().hot); ui.painter().line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], s); ui.painter().line_segment([c + vec2(-2.0, -4.0), c + vec2(4.0, -4.0)], s); ui.painter().line_segment([c + vec2(4.0, -4.0), c + vec2(4.0, 2.0)], s); x += w + 10.0; }
    }
    pub fn hello_window(&mut self, ctx: &egui::Context) {
        if !self.x.hello { return; } let q = ctx.content_rect(); let mut go = false;
        egui::Area::new(id("bienvenida")).order(egui::Order::Foreground).fixed_pos(q.min).constrain(false).show(ctx, |ui| {
            ui.allocate_exact_size(q.size(), Sense::click_and_drag()); let p = ui.painter().clone(); p.rect_filled(q, 0.0, pal().bg);
            // Dos ondas que se cruzan, una por plato.
            let t = ui.input(|i| i.time) as f32; let mid = q.top() + q.height() * 0.32; for (k, c) in pal().col.iter().enumerate() { for layer in 0..3 { let l = layer as f32; let v: Vec<_> = (0..=150).map(|i| { let u = i as f32 / 150.0; let env = (u * std::f32::consts::PI).sin().powi(2); let y = (u * (15.0 + l * 4.0) + t * (0.9 + l * 0.25) * if k == 0 { 1.0 } else { -1.0 } + k as f32 * 1.7).sin() * env * (78.0 - l * 20.0); pos2(q.left() + u * q.width(), mid + y) }).collect(); for s in v.windows(2) { let far = (((s[0].x - q.center().x).abs() - 200.0) / 170.0).clamp(0.0, 1.0); if far > 0.0 { p.line_segment([s[0], s[1]], Stroke::new(2.2 - l * 0.6, mix(pal().bg, *c, (0.68 - l * 0.18) * far))); } } } }
            let c = q.center().x; let logo = ui.painter().layout_no_wrap("404".into(), bold(104.0), pal().ink); let hz = ui.painter().layout_no_wrap("Hz".into(), bold(104.0), pal().col[0]); let w = logo.size().x + 26.0 + hz.size().x; let y = mid - logo.size().y / 2.0; let x = c - w / 2.0; let lw = logo.size().x; p.galley(pos2(x, y), logo, pal().ink); p.galley(pos2(x + lw + 26.0, y), hz, pal().col[0]);
            let y = mid + 112.0; text(ui, pos2(c, y), Align2::CENTER_CENTER, "Tu cabina de DJ", font(16.0), pal().dim, 500.0); text(ui, pos2(c, y + 40.0), Align2::CENTER_CENTER, &format!("Creado por {AUTHOR}"), bold(22.0), pal().ink, 600.0); self.links(ui, r(q.left(), y + 66.0, q.width(), 42.0), true);
            let y = y + 158.0; text(ui, pos2(c, y), Align2::CENTER_CENTER, "¿Cuál es tu nombre de DJ?", bold(13.0), pal().ink, 400.0); let f = Rect::from_center_size(pos2(c, y + 34.0), vec2(320.0, 42.0)); let e = ui.put(f, TextEdit::singleline(&mut self.store.dj).id(id("bienvenida-dj")).font(bold(16.0)).align(Align2::CENTER_CENTER).hint_text("Escríbelo aquí").char_limit(40)); if e.changed() { self.touch(); } if self.x.hello_new { self.x.hello_new = false; e.request_focus(); }
            let b = Rect::from_center_size(pos2(c, y + 88.0), vec2(320.0, 44.0)); go = button_as(ui, b, "entrar", "Entrar a la cabina", Look { fill: pal().col[0], ink: pal().well, strong: true, font: 14.0, ..flat() }, "").clicked() || ui.input(|i| i.key_pressed(Key::Enter));
            let s = "No mostrar al abrir"; let z = Rect::from_center_size(pos2(c, y + 132.0), vec2(200.0, 26.0)); let h = ui.interact(z, ui.scope_id().with("no-mostrar"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand); let bx = r(z.left() + 20.0, z.center().y - 7.0, 14.0, 14.0); ui.painter().rect(bx, 3.0, if self.store.no_hello { pal().hot } else { pal().well }, Stroke::new(1.0, pal().dim), StrokeKind::Inside); text(ui, pos2(bx.right() + 9.0, z.center().y), Align2::LEFT_CENTER, s, font(11.5), if h.hovered() { pal().ink } else { pal().dim }, 170.0); if h.clicked() { self.store.no_hello ^= true; self.touch(); }
        });
        if go { self.close_hello(ctx); } else { ctx.request_repaint_after(Duration::from_millis(16)); }
    }
    pub fn close_hello(&mut self, ctx: &egui::Context) { self.x.hello = false; ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) }); }
}
