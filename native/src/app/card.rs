//! Controlador con tarjeta de sonido propia: al conectarlo pregunta una sola vez por dónde oír y lo recuerda.
use super::*;
#[derive(Default)]
pub struct Card { /// Lista de tarjetas que se espera para mirar si ya está la del controlador.
    wait: Option<u32>, look: Option<(String, u8, Instant)>, ask: Option<(String, String)>, using: Option<(String, String)> }
impl App {
    /// Los mandos funcionan desde el primer momento; el sonido del aparato tarda un poco más en aparecer.
    pub fn card_here(&mut self, name: String) { if self.shot.is_some() && std::env::var_os("HZ404_CARD").is_none() { return; } self.x.card.look = Some((name, 0, Instant::now())); }
    pub fn card_tick(&mut self) {
        let Some((name, n, t)) = self.x.card.look.clone() else { return }; if t.elapsed() < Duration::from_millis(700) { return; }
        match self.x.card.wait { None => { self.find_cards(); self.x.card.wait = Some(self.x.carded); return; } Some(k) if k == self.x.carded => return, _ => self.x.card.wait = None }
        let Some(card) = output::card_of(&name, &self.devices) else { self.x.card.look = (n < 8).then(|| (name, n + 1, Instant::now())); return }; self.x.card.look = None; self.x.card.using = Some((name.clone(), card.clone()));
        if self.store.routes.iter().any(|r| r.card.as_ref() == Some(&card)) { if self.routes != self.store.routes && self.reopen(self.store.routes.clone()) { self.status = format!("{name}: sonido listo"); } } else if !self.store.asked.contains(&name) { self.x.card.ask = Some((name, card)); }
    }
    /// Si se va una tarjeta que sonaba, sigue lo demás; sin Master, vuelve a la salida del equipo. La elección se conserva para la próxima vez.
    pub fn card_gone(&mut self, name: &str) {
        if self.x.card.look.as_ref().is_some_and(|l| l.0 == name) { self.x.card.look = None; } if self.x.card.ask.as_ref().is_some_and(|a| a.0 == name) { self.x.card.ask = None; }
        let Some((_, card)) = self.x.card.using.take_if(|u| u.0 == name) else { return }; if !self.routes.iter().any(|r| r.card.as_ref() == Some(&card)) { return; }
        let main = self.routes.iter().find(|r| r.src == output::MASTER).or(self.routes.first()).and_then(|r| r.card.clone()); self.routes.retain(|r| r.card.as_ref() != Some(&card));
        // La música que sale por otra tarjeta no se corta.
        if main.as_ref() == Some(&card) { self.reopen(output::preset(0, None)); self.status = format!("{name} desconectado: suena por el equipo"); } else { self.status = format!("{name} desconectado: sin audífonos"); }
    }
    pub fn card_window(&mut self, ctx: &egui::Context) {
        if self.x.hello { return; } let Some((name, card)) = self.x.card.ask.clone() else { return }; let size = vec2(500.0, 262.0); let mut pick = None;
        egui::Window::new("Sonido del controlador").title_bar(false).resizable(false).fixed_size(size).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().line)).corner_radius(10.0).shadow(egui::Shadow { offset: [0, 10], blur: 40, spread: 4, color: Color32::from_black_alpha(150) })).show(ctx, |ui| {
            let (q, _) = ui.allocate_exact_size(size, Sense::hover()); let x = q.left() + 26.0; let w = q.width() - 52.0; text(ui, pos2(x, q.top() + 32.0), Align2::LEFT_CENTER, &format!("{name} conectado"), bold(17.0), pal().ink, w);
            text(ui, pos2(x, q.top() + 60.0), Align2::LEFT_CENTER, "Los mandos ya funcionan. ¿Por dónde quieres oír?", font(12.5), pal().ink, w);
            for (i, s) in ["Todo por el controlador, con sus audífonos", "Música por este equipo, audífonos por el controlador", "Todo por este equipo, sin audífonos"].iter().enumerate() { let look = if i == 0 { Look { fill: pal().col[0], ink: pal().well, strong: true, font: 13.0, ..flat() } } else { Look { font: 13.0, ..hollow() } }; if button_as(ui, r(x, q.top() + 84.0 + i as f32 * 46.0, w, 38.0), ("por", i), s, look, "").clicked() { pick = Some(i); } }
            text(ui, pos2(x, q.bottom() - 22.0), Align2::LEFT_CENTER, "Puedes cambiarlo en Configuración, Audio.", font(11.5), pal().dim, w);
        });
        let Some(p) = pick else { return }; self.x.card.ask = None; self.store.asked.push(name.clone()); self.touch(); let mut l = output::preset((p < 2) as u8, Some(card)); if p == 1 { l[0].card = None; } if p < 2 && self.reopen(l.clone()) { self.store.routes = l; self.status = format!("{name}: música y audífonos listos"); }
    }
}
