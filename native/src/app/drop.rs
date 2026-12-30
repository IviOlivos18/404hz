//! Archivos arrastrados desde otra aplicación (el gestor de archivos): van a la sección donde se sueltan.
use super::*;
use super::yt::To;

/// Sitio donde se puede soltar. Se apuntan al dibujar cada cuadro.
#[derive(Clone, PartialEq)]
pub enum Zone { Deck(usize), /// Automix si es verdadero; si no, la lista de preparación.
    Side(bool), Karaoke, Pad(usize), /// El sampler fuera de sus pads.
    Sounds, List(String), /// Pestaña del panel lateral.
    Tab(usize) }
#[derive(Default)]
pub struct Drops { pub zones: Vec<(Rect, Zone)>, at: Option<egui::Pos2> }

/// Dónde está el ratón, en píxeles de la ventana. Mientras se arrastra desde otra aplicación la ventana no recibe sus movimientos: hay que preguntarlo.
#[cfg(target_os = "linux")]
fn pointer(frame: &eframe::Frame, _: &egui::Context) -> Option<egui::Pos2> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle}; use x11rb::{protocol::xproto::ConnectionExt, rust_connection::RustConnection};
    static LINK: std::sync::OnceLock<Option<RustConnection>> = std::sync::OnceLock::new();
    let w = match frame.window_handle().ok()?.as_raw() { RawWindowHandle::Xlib(h) => h.window as u32, RawWindowHandle::Xcb(h) => h.window.get(), _ => return None };
    let c = LINK.get_or_init(|| x11rb::connect(None).ok().map(|c| c.0)).as_ref()?; let r = c.query_pointer(w).ok()?.reply().ok()?; r.same_screen.then(|| pos2(r.win_x as f32, r.win_y as f32))
}
#[cfg(windows)]
fn pointer(frame: &eframe::Frame, _: &egui::Context) -> Option<egui::Pos2> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle}; #[repr(C)] struct P { x: i32, y: i32 }
    #[link(name = "user32")] unsafe extern "system" { fn GetCursorPos(p: *mut P) -> i32; fn ScreenToClient(w: isize, p: *mut P) -> i32; }
    let RawWindowHandle::Win32(h) = frame.window_handle().ok()?.as_raw() else { return None }; let mut p = P { x: 0, y: 0 };
    // SAFETY: `p` vive durante las dos llamadas y la ventana es la de este cuadro.
    unsafe { GetCursorPos(&mut p) != 0 && ScreenToClient(h.hwnd.get(), &mut p) != 0 }.then(|| pos2(p.x as f32, p.y as f32))
}
#[cfg(target_os = "macos")]
fn pointer(_: &eframe::Frame, ctx: &egui::Context) -> Option<egui::Pos2> {
    use std::ffi::c_void; #[repr(C)] struct P { x: f64, y: f64 }
    #[link(name = "ApplicationServices", kind = "framework")] unsafe extern "C" { fn CGEventCreate(s: *const c_void) -> *const c_void; fn CGEventGetLocation(e: *const c_void) -> P; }
    #[link(name = "CoreFoundation", kind = "framework")] unsafe extern "C" { fn CFRelease(e: *const c_void); }
    // SAFETY: el evento se comprueba antes de usarlo y se suelta una sola vez.
    let p = unsafe { let e = CGEventCreate(std::ptr::null()); if e.is_null() { return None; } let p = CGEventGetLocation(e); CFRelease(e); p };
    let (inner, native) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().native_pixels_per_point)); let k = native.unwrap_or(1.0); Some(pos2(p.x as f32 * k, p.y as f32 * k) - inner?.min.to_vec2() * ctx.pixels_per_point())
}
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn pointer(_: &eframe::Frame, _: &egui::Context) -> Option<egui::Pos2> { None }

impl App {
    /// Va después de dibujar, con las zonas de este cuadro.
    pub fn files_tick(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let (over, got) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>())); if !over && got.is_empty() { self.x.drops.at = None; return; }
        if let Some(p) = pointer(frame, ctx) { self.x.drops.at = Some((p.to_vec2() / ctx.pixels_per_point()).to_pos2()); }
        let hit = self.x.drops.at.and_then(|p| self.x.drops.zones.iter().rev().find(|z| z.0.contains(p)).cloned());
        if got.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30)); let Some((q, z)) = hit else { return }; let col = match &z { Zone::Deck(d) => if self.playing(*d) { Color32::from_rgb(0xe8, 0x50, 0x5b) } else { pal().col[*d] }, Zone::Tab(i) => { self.x.side = *i; pal().hot } _ => pal().hot };
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id("soltar"))).rect(q, 6.0, col.gamma_multiply(0.22), Stroke::new(2.0, col), StrokeKind::Inside); return;
        }
        // Sin saber dónde se soltó vale el panel que está abierto; nunca un plato.
        let to = match (hit.map(|h| h.1), self.x.drops.at) { (None, None) => tab(self.x.side), (Some(Zone::Tab(i)), _) => { self.x.side = i; tab(i) } (z, _) => z };
        let mut songs = vec![];
        for p in got {
            let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if p.is_dir() { if matches!(to, Some(Zone::Pad(_) | Zone::Sounds)) { self.sounds_folder(p, ctx); } else { self.add_root(p); } } else if ["glsl", "frag"].contains(&ext.as_str()) { self.fx_file(&p); } else if ["m3u", "m3u8", "xml"].contains(&ext.as_str()) { self.import_list(&p); }
            else if library::playable(&p) { songs.push(self.known(&p).unwrap_or_else(|| Track { added: library::now(), ..library::track(&p) })); } else { self.status = format!("404 Hz no abre {}", p.file_name().unwrap_or_default().to_string_lossy()); }
        }
        if !songs.is_empty() { self.put_songs(songs, to); }
    }
    fn put_songs(&mut self, l: Vec<Track>, to: Option<Zone>) {
        match to { Some(Zone::Deck(d)) => { self.load(d, l[0].clone()); return; } Some(Zone::Pad(k)) => { self.sounds_add(l.into_iter().map(|t| t.path).collect(), Some(k)); return; } Some(Zone::Sounds) => { self.sounds_add(l.into_iter().map(|t| t.path).collect(), None); return; } _ => {} }
        for t in &l { self.store.tracks.entry(t.path.clone()).or_insert(t.clone()); } self.work.scan_first(l.iter().filter(|t| t.dur == 0.0 && !t.bad).cloned().collect());
        let what = if l.len() == 1 { format!("{} está", l[0].title) } else { format!("{} pistas están", l.len()) };
        match to {
            Some(Zone::Side(true)) => self.enqueue(l),
            Some(Zone::Side(false)) => { for t in l { if !self.store.staged.contains(&t.path) { self.store.staged.push(t.path); } } self.status = format!("{what} en la lista"); }
            Some(Zone::Karaoke) => for t in l { self.sing_add(t); },
            Some(Zone::List(n)) => { for t in l { if let Some(e) = self.store.tracks.get_mut(&t.path) && !e.lists.contains(&n) { e.lists.push(n.clone()); } } self.status = format!("{what} en {n}"); }
            _ => self.status = format!("{what} en la biblioteca. Para tocar, suelta en un plato"),
        }
        self.touch();
    }
    /// Canción arrastrada dentro de la app y soltada en Karaoke.
    pub fn karaoke_drop(&mut self, ui: &Ui, q: Rect) {
        self.x.drops.zones.push((q, Zone::Karaoke)); if !ui.input(|i| i.pointer.any_released() && i.pointer.interact_pos().is_some_and(|p| q.contains(p))) { return; }
        if let Some(t) = egui::DragAndDrop::take_payload::<Track>(ui.ctx()) && !self.youtube_drop(&t, To::Karaoke) { self.sing_add((*t).clone()); }
    }
}
/// Lo que recibe cada pestaña del panel lateral.
fn tab(i: usize) -> Option<Zone> { match i { 0 => Some(Zone::Side(false)), 2 => Some(Zone::Sounds), 3 => Some(Zone::Side(true)), 4 => Some(Zone::Karaoke), _ => None } }
