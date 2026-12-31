//! Golpes de la canción: dónde entra cada bombo, caja o platillo, y con qué color se ven.
use super::*;
use hz404_core::analysis::Wave;
pub type Hits = Arc<[Vec<u32>; 3]>;
/// Nombre, qué se oye ahí y color de fábrica de cada banda.
pub const BANDS: [(&str, &str, [u8; 3]); 3] = [("Graves", "Bombo y bajo", [0xff, 0x2a, 0x3c]), ("Medios", "Voz, caja y melodía", [0x2c, 0xf0, 0x5a]), ("Agudos", "Platillos y brillo", [0x4a, 0x6c, 0xff])];

/// Un golpe es una subida brusca que destaca sobre lo que hay en el medio segundo de alrededor.
fn band(v: &[u8]) -> Vec<u32> {
    let n = v.len(); if n < 16 { return vec![]; } let rise: Vec<f32> = (0..n).map(|i| { let before = v[i.saturating_sub(4)..i].iter().min().copied().unwrap_or(0); (v[i] as f32 - before as f32).max(0.0) }).collect();
    let mut sum = vec![0f64; n + 1]; for i in 0..n { sum[i + 1] = sum[i] + rise[i] as f64; } let mut out: Vec<u32> = vec![];
    for i in 0..n {
        let (a, b) = (i.saturating_sub(48), (i + 48).min(n)); let mean = ((sum[b] - sum[a]) / (b - a) as f64) as f32; if rise[i] < 22.0 || rise[i] < mean * 2.2 { continue; }
        if rise[i.saturating_sub(6)..i].iter().any(|x| *x >= rise[i]) || rise[i + 1..(i + 7).min(n)].iter().any(|x| *x > rise[i]) { continue; } if out.last().is_some_and(|l| i as u32 - l < 12) { continue; } out.push(i as u32);
    } out
}
pub fn find(w: &Wave) -> Hits { Arc::new([band(&w.lo), band(&w.mi), band(&w.hi)]) }

impl App {
    pub fn band_color(&self, i: usize) -> Color32 { let c = self.store.hits[i].unwrap_or(BANDS[i].2); readable(Color32::from_rgb(c[0], c[1], c[2])) }
    /// Colores de la onda: graves, medios y agudos.
    pub fn tones(&self, d: usize) -> [Color32; 3] { let col = pal().col[d]; match self.store.wave % 3 { 1 => [0, 1, 2].map(|i| self.band_color(i)), 2 => [col; 3], _ => [mix(col, Color32::BLACK, 0.45), col, mix(col, Color32::WHITE, 0.78)] } }
    /// Tres filas finas sobre la onda, una por banda.
    pub fn marks(&self, m: &mut Mesh, d: usize, lane: Rect, from: f64, to: f64, at: &dyn Fn(f64) -> f32) {
        if self.store.no_marks { return; } let hop = HOP as f64; for (i, l) in self.decks[d].hits.iter().enumerate() { let c = self.band_color(i); let y = lane.top() + 13.0 + (2 - i) as f32 * 5.0; let a = l.partition_point(|h| (*h as f64) * hop < from); for h in l[a..].iter().take_while(|h| (**h as f64) * hop < to) { m.add_colored_rect(r(at((*h as f64 + 0.5) * hop) - 1.5, y, 3.0, 4.0), c); } }
    }
}
#[cfg(test)]
mod tests {
    /// Bombo cada 100 bloques, platillo a contratiempo y una nota sostenida que no cuenta.
    #[test] fn finds_kicks_and_hats() {
        let hit = |i: usize, p: usize, off: usize| { let k = (i + 1000 - off) % p; (220.0 * (-(k as f32) / 14.0).exp()) as u8 }; let n = 1000; let w = super::Wave { lo: (0..n).map(|i| hit(i, 100, 20)).collect(), mi: vec![120; n], hi: (0..n).map(|i| hit(i, 50, 0)).collect(), body: Default::default() }; let h = super::find(&w);
        assert_eq!(h[0], (0..10).map(|k| k * 100 + 20).collect::<Vec<u32>>()); assert_eq!(h[2].len(), 20); assert!(h[1].len() <= 1, "{:?}", h[1]);
    }
}
