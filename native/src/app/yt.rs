//! YouTube en el panel de abajo: se arrastra un resultado a un plato, a una lista o a Automix y la app se encarga del audio.
//! Se enseña lo mismo que busca YouTube, en su orden; cualquiera se baja con yt-dlp o usa un archivo propio enlazado.
use super::*;
use crate::youtube::{self, Video};

const MARK: &str = "youtube:";
/// Dónde va la canción cuando termine de bajar.
#[derive(Clone)]
pub enum To { Deck(usize, u64), List(String), Side(bool), Karaoke }
/// Texto comparable: minúsculas, sin signos.
fn plain(s: &str) -> String { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ") }
fn folder() -> PathBuf { dirs::audio_dir().or(dirs::home_dir()).unwrap_or_default().join("404 Hz").join("YouTube") }
fn names(v: &Video) -> (String, String) { match v.title.split_once(" - ") { Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => (t.trim().into(), a.trim().into()), _ => (v.title.clone(), v.channel.clone()) } }

/// Ruta, título y artista, listos para comparar. Lo que bajó la propia app no cuenta.
fn names_of<'a>(l: impl Iterator<Item = &'a Track>) -> Vec<(PathBuf, String, String)> { let home = folder(); l.filter(|t| !t.path.starts_with(&home)).map(|t| (t.path.clone(), plain(&t.title), plain(&t.artist))).collect() }
/// La canción de la biblioteca que es la del vídeo: su título y su artista salen en él.
fn same(v: &Video, l: &[(PathBuf, String, String)]) -> Option<PathBuf> {
    let all = format!(" {} {} ", plain(&v.title), plain(&v.channel)); let has = |w: &str| w.len() > 2 && all.match_indices(w).any(|(i, _)| all[..i].ends_with(' ') && all[i + w.len()..].starts_with(' '));
    l.iter().filter(|(p, a, b)| has(a) && has(b) && p.is_file()).max_by_key(|x| x.1.len()).map(|x| x.0.clone())
}
/// Qué resultados ya se tienen, y con qué se hizo la cuenta.
pub struct Own { map: HashMap<String, Option<PathBuf>>, key: (usize, String, usize, usize, usize, bool), at: Instant, busy: bool, over: (String, Instant), top: String, new: (std::sync::mpsc::Sender<HashMap<String, Option<PathBuf>>>, std::sync::mpsc::Receiver<HashMap<String, Option<PathBuf>>>) }
impl Default for Own { fn default() -> Self { Self { map: HashMap::new(), key: Default::default(), at: Instant::now(), busy: false, over: (String::new(), Instant::now()), top: String::new(), new: std::sync::mpsc::channel() } } }

impl App {
    pub fn is_youtube(t: &Track) -> bool { t.path.to_str().is_some_and(|p| p.starts_with(MARK)) }
    /// Busca por título o por enlace.
    pub fn youtube_search(&mut self, ctx: &egui::Context) {
        let query = self.x.yt.query.trim().to_owned(); if query.is_empty() { return; }
        let id = youtube::video_id(&query); if id.is_none() && (query.len() > 500 || query.contains("://")) { self.x.yt.note = "Escribe un título o pega un enlace válido de YouTube.".into(); return; }
        let ctx = ctx.clone(); let wake = move || ctx.request_repaint();
        match id { Some(id) => self.x.yt.begin_search(query, move |_, _, _| Ok(vec![youtube::look_up(&id)]), wake), None => self.x.yt.begin_search(query, youtube::search_with_ytdlp, wake) }
    }
    /// Pide la siguiente tanda de resultados sin borrar los que ya se ven.
    pub fn youtube_more(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone(); let wake = move || ctx.request_repaint();
        self.x.yt.load_more(youtube::search_with_ytdlp, wake);
    }
    /// Pista local enlazada al vídeo o, si no hay, la misma canción en tu biblioteca.
    pub fn youtube_track(&self, v: &Video) -> Option<Track> {
        // Si lo bajó la app en el otro formato, se baja también en el elegido.
        let other = if self.store.yt_mp4 { "mp3" } else { "mp4" }; let wrong = |p: &Path| p.starts_with(folder()) && p.extension().is_some_and(|e| e == other);
        if let Some(p) = self.x.yt.local(&v.id).filter(|p| p.is_file()) { if wrong(p) { return None; } return self.known(p).or_else(|| { let (title, artist) = names(v); Some(Track { path: p.into(), title, artist, size: std::fs::metadata(p).map_or(0, |m| m.len()), added: library::now(), lists: vec!["YouTube".into()], ..Default::default() }) }); }
        if let Some(p) = self.x.yt_own.map.get(&v.id) { return p.as_ref().and_then(|p| self.store.tracks.get(p)).filter(|t| t.path.is_file()).cloned(); }
        let l = names_of(self.store.tracks.values()); same(v, &l).and_then(|p| self.store.tracks.get(&p)).cloned()
    }
    /// ¿Ya se tiene? Es solo consultar: se llama en cada cuadro por cada fila.
    pub fn youtube_have(&self, id: &str) -> bool { self.x.yt_own.map.get(id).is_some_and(|p| p.is_some()) }
    /// Compara los resultados con la biblioteca en otro hilo, y solo cuando algo cambió. Hacerlo al dibujar dejaba la ventana a tirones.
    fn youtube_own(&mut self) {
        let o = &mut self.x.yt_own; if let Ok(m) = o.new.1.try_recv() { o.map = m; o.busy = false; } if self.x.yt.rows.is_empty() || o.busy { return; }
        let key = (self.x.yt.rows.len(), self.x.yt.rows.first().map(|v| v.id.clone()).unwrap_or_default(), self.store.tracks.len(), self.x.heard as usize, self.x.yt.jobs.len(), self.store.yt_mp4); let age = o.at.elapsed();
        // De vez en cuando se repite igual, por si se borró un archivo o se quitó un disco.
        if age < Duration::from_secs(if key.0 == o.key.0 && key.1 == o.key.1 && key.4 == o.key.4 && key.5 == o.key.5 { if key == o.key { 15 } else { 2 } } else { 0 }) { return; }
        (o.key, o.busy, o.at) = (key, true, Instant::now()); let raw: Vec<(PathBuf, String, String)> = self.store.tracks.values().map(|t| (t.path.clone(), t.title.clone(), t.artist.clone())).collect();
        let rows: Vec<(Video, Option<PathBuf>)> = self.x.yt.rows.iter().map(|v| (v.clone(), self.x.yt.local(&v.id).map(PathBuf::from))).collect(); let other = if self.store.yt_mp4 { "mp3" } else { "mp4" }; let (tx, c) = (self.x.yt_own.new.0.clone(), self.x.ctx.clone());
        std::thread::spawn(move || { let home = folder(); let l: Vec<_> = raw.into_iter().filter(|r| !r.0.starts_with(&home)).map(|r| (r.0, plain(&r.1), plain(&r.2))).collect();
            let m = rows.into_iter().map(|(v, own)| { let p = match own.filter(|p| p.is_file()) { Some(p) => Some(p).filter(|p| !(p.starts_with(&home) && p.extension().is_some_and(|e| e == other))), None => same(&v, &l) }; (v.id, p) }).collect(); let _ = tx.send(m); c.request_repaint(); });
    }
    /// Lo que viaja con el cursor al arrastrar un resultado.
    pub fn youtube_payload(&self, v: &Video) -> Track { self.youtube_track(v).unwrap_or_else(|| { let (title, artist) = names(v); Track { path: format!("{MARK}{}", v.id).into(), title, artist, dur: v.dur as f64, ..Default::default() } }) }
    /// Devuelve false si la pista no es de YouTube y hay que tratarla como siempre.
    pub fn youtube_drop(&mut self, t: &Track, to: To) -> bool {
        if !Self::is_youtube(t) { return false; } let id = t.path.to_string_lossy()[MARK.len()..].to_owned(); let Some(v) = self.x.yt.rows.iter().find(|v| v.id == id).cloned().or_else(|| self.x.yt.jobs.get(&id).map(|j| j.video.clone())) else { return true };
        if let Some(t) = self.youtube_track(&v) { self.youtube_place(t, to); return true; }
        if let To::Deck(d, _) = to { for j in self.x.yt.jobs.values_mut() { if matches!(j.to, To::Deck(k, _) if k == d) { j.to = To::List("YouTube".into()); } } }
        self.status = format!("Bajando {}", t.title); self.x.yt.fetch(v, folder(), self.store.yt_mp4, to); true
    }
    fn youtube_place(&mut self, mut t: Track, to: To) {
        if let To::List(l) = &to { if !self.store.lists.contains(l) { self.store.lists.push(l.clone()); } if !t.lists.contains(l) { t.lists.push(l.clone()); } }
        self.store.tracks.insert(t.path.clone(), t.clone()); if t.dur == 0.0 { self.work.scan_all(vec![t.clone()]); } self.touch();
        match to { To::Deck(d, n) if self.decks[d].ticket == n && !self.playing(d) => self.load(d, t), To::Deck(..) => self.status = format!("{} está en la lista YouTube", t.title), To::List(l) => self.status = format!("{} está en {l}", t.title), To::Side(true) => self.enqueue(vec![t]), To::Karaoke => self.sing_add(t), To::Side(false) => { if !self.store.staged.contains(&t.path) { self.store.staged.push(t.path); self.touch(); } } }
    }
    pub fn youtube_debug(&self) -> serde_json::Value { serde_json::json!([self.x.yt.rows.len(), self.x.yt.jobs.len(), 0, self.x.yt.note, self.x.yt.rows.iter().map(|v| format!("{} · {}", v.title, v.channel)).collect::<Vec<_>>()]) }
    /// Recoge búsquedas y descargas terminadas.
    pub fn youtube_tick(&mut self) {
        self.x.yt.poll(); self.youtube_own();
        // Lo más buscado suele ser lo primero: esos dos se preparan sin esperar a que se señalen.
        let top = self.x.yt.rows.first().map(|v| v.id.clone()).unwrap_or_default(); if self.x.yt_own.top != top { if !self.store.yt_mp4 { for id in self.x.yt.rows.iter().take(2).map(|v| v.id.clone()).collect::<Vec<_>>() { self.x.yt.prepare(&id); } } self.x.yt_own.top = top; }
        if !self.x.yt.jobs.is_empty() { self.x.ctx.request_repaint_after(Duration::from_millis(100)); }
        // Con unos segundos bajados ya se pone en el plato; lo demás llega mientras suena.
        let ready: Vec<_> = self.x.yt.jobs.iter().filter(|(_, j)| !j.started).filter_map(|(id, j)| match j.to { To::Deck(d, n) => j.ready().map(|l| (id.clone(), d, n, j.video.clone(), l)), _ => None }).collect();
        for (id, d, n, v, (tmp, last, done)) in ready {
            if self.decks[d].ticket != n || self.playing(d) { continue; } let (title, artist) = names(&v); let t = Track { path: last, title, artist, dur: v.dur as f64, added: library::now(), lists: vec!["YouTube".into()], ..Default::default() };
            if let Some(j) = self.x.yt.jobs.get_mut(&id) { j.started = true; j.to = To::List("YouTube".into()); } self.forget_loop(d); let k = &mut self.decks[d]; k.ticket += 1; k.loading = true; let n = k.ticket; self.status = format!("Cargando {}…", t.title); self.work.play_growing(d, n, t, tmp, done);
        }
        for (job, r) in self.x.yt.finished() { match r {
            Ok(p) => { let root = library::Store::file().parent().map(PathBuf::from).unwrap_or_default(); if let Err(e) = self.x.yt.link(&root, &job.video.id, p.clone()) { eprintln!("youtube: {e}"); }
                if !self.store.lists.iter().any(|l| l == "YouTube") { self.store.lists.push("YouTube".into()); } self.status = String::new(); if let Some(t) = self.youtube_track(&job.video) { self.youtube_place(t, job.to); } }
            Err(e) => self.status = if e.is_empty() { "Descarga cancelada".into() } else { format!("{}: {e}", job.video.title) } } }
    }
    /// Progreso encima de la onda del plato que espera la canción.
    pub fn youtube_wait(&self, ui: &Ui, d: usize, q: Rect) {
        let Some(j) = self.x.yt.jobs.values().find(|j| matches!(j.to, To::Deck(k, _) if k == d)) else { return }; let b = r(q.left() + 13.0, q.top() + 55.0, q.width() - 26.0, 32.0); let k = j.part(); let col = pal().col[d];
        ui.painter().rect(b, 4.0, pal().well, Stroke::new(1.0, col), StrokeKind::Inside); ui.painter().rect_filled(r(b.left() + 1.0, b.top() + 1.0, (b.width() - 2.0) * k, b.height() - 2.0), 3.0, mix(pal().well, col, 0.38)); text(ui, b.center(), Align2::CENTER_CENTER, &if k > 0.0 { format!("Bajando {} · {:.0} %", j.video.title, k * 100.0) } else { format!("Preparando {}", j.video.title) }, bold(11.5), pal().ink, b.width() - 20.0);
    }

    /// Resultados en el área derecha del panel inferior.
    pub fn youtube_panel(&mut self, ui: &mut Ui, list: Rect) {
        let rows: Vec<Video> = self.x.yt.rows.clone(); let mut over: Option<String> = None; let mut load = None; let mut pick = None; let mut stop = None;
        ui.painter().rect_filled(r(list.left(), list.top(), list.width(), 24.0), 0.0, mix(pal().panel, pal().ink, 0.05)); let end = 214.0;
        text(ui, pos2(list.left() + 74.0, list.top() + 12.0), Align2::LEFT_CENTER, "Título", font(10.0), pal().dim, 100.0); text(ui, pos2(list.right() - end, list.top() + 12.0), Align2::LEFT_CENTER, "Duración", font(10.0), pal().dim, 70.0);
        let body = Rect::from_min_max(pos2(list.left(), list.top() + 25.0), list.max); let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body)); c.spacing_mut().item_spacing.y = 0.0;
        if rows.is_empty() { text(ui, body.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, if self.x.yt.busy { "Buscando en YouTube…" } else { "Busca una canción o pega un enlace" }, font(13.0), pal().dim, body.width() - 24.0); text(ui, body.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, "Después arrástrala a un plato, a una lista o a Automix", font(10.5), pal().dim, body.width() - 24.0); return; }
        let mut more = false;
        egui::ScrollArea::vertical().id_salt("youtube").auto_shrink(false).show(&mut c, |ui| {
            for (i, v) in rows.iter().enumerate() {
                let (q, x) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click_and_drag()); if !ui.is_rect_visible(q) && !x.dragged() { continue; } let own = self.youtube_have(&v.id); if !own && !self.store.yt_mp4 && x.contains_pointer() { over = Some(v.id.clone()); } let job = self.x.yt.jobs.get(&v.id).map(|j| j.part()); if x.hovered() || i % 2 == 1 { ui.painter().rect_filled(q, 0.0, mix(pal().panel, pal().ink, if x.hovered() { 0.09 } else { 0.03 })); }
                for d in 0..2 { if button_as(ui, r(q.left() + 9.0 + d as f32 * 32.0, q.top() + 9.0, 28.0, 22.0), ("yta", &v.id, d), ["A", "B"][d], Look { ink: pal().col[d], strong: true, ..hollow() }, ["Cargar en el plato A", "Cargar en el plato B"][d]).clicked() { load = Some((d, v.clone())); } }
                let w = q.width() - end - 84.0; let (note, tone) = if own { ("En tu biblioteca", pal().col[1]) } else { ("Se baja al cargarla", pal().dim) };
                let old = self.x.yt_own.map.get(&v.id).and_then(|p| p.as_ref()).is_some_and(|p| self.x.played.contains(p)); let n = text(ui, pos2(q.left() + 74.0, q.top() + 13.0), Align2::LEFT_CENTER, &v.title, font(12.0), if old { pal().dim } else { pal().ink }, w); if old { strike(ui, n, pal().ink); } text(ui, pos2(q.left() + 74.0, q.top() + 29.0), Align2::LEFT_CENTER, &if v.channel.is_empty() { note.to_string() } else { format!("{} · {note}", v.channel) }, font(10.0), tone, w);
                if v.dur > 0 { text(ui, pos2(q.right() - end, q.center().y), Align2::LEFT_CENTER, &clock(v.dur as f64), mono(11.0), pal().ink, 60.0); } let b = r(q.right() - 134.0, q.top() + 9.0, 124.0, 22.0);
                if let Some(k) = job { let b = b.with_max_x(b.right() - 28.0); ui.painter().rect(b, 4.0, pal().well, Stroke::new(1.0, pal().line), StrokeKind::Inside); ui.painter().rect_filled(r(b.left() + 1.0, b.top() + 1.0, (b.width() - 2.0) * k, 20.0), 3.0, mix(pal().well, pal().hot, 0.5)); text(ui, b.center(), Align2::CENTER_CENTER, &format!("{:.0} %", k * 100.0), bold(10.5), pal().ink, 80.0); let z = r(b.right() + 4.0, b.top(), 24.0, 22.0); if button_as(ui, z, ("ytx", &v.id), "", hollow(), "Cancelar la descarga").clicked() { stop = Some(v.id.clone()); } glyph(ui, Icon::Cross, z.center(), pal().ink); }
                else if button_as(ui, b, ("ytl", &v.id), if own { "Cambiar archivo" } else { "Elegir archivo…" }, hollow(), "Usar un archivo de tu equipo para este vídeo").clicked() { pick = Some(v.clone()); }
                if x.double_clicked() { load = Some(((0..2).find(|d| !self.playing(*d)).unwrap_or(1), v.clone())); } if x.drag_started() || x.dragged() && !egui::DragAndDrop::has_any_payload(ui.ctx()) { x.dnd_set_drag_payload(self.youtube_payload(v)); }
            }
            if !rows.is_empty() && (self.x.yt.more || self.x.yt.more_busy || !self.x.yt.more_note.is_empty()) {
                ui.add_space(6.0);
                let (q, x) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                let ready = self.x.yt.more && !self.x.yt.more_busy && self.x.yt.more_note.is_empty();
                if ready && x.hovered() { ui.painter().rect_filled(q, 4.0, mix(pal().panel, pal().ink, 0.07)); }
                let (msg, col) = if self.x.yt.more_busy { ("Cargando más resultados…".to_owned(), pal().dim) } else if !self.x.yt.more_note.is_empty() { (format!("{} · Toca para reintentar", self.x.yt.more_note), pal().hot) } else { ("Cargar más resultados".to_owned(), mix(pal().dim, pal().ink, 0.35)) };
                text(ui, q.center(), Align2::CENTER_CENTER, &msg, font(11.0), col, q.width() - 20.0);
                let near = q.top() <= ui.clip_rect().bottom() + 160.0;
                if (x.clicked() && !self.x.yt.more_busy) || (near && ready) { more = true; }
            }
        });
        if more { self.youtube_more(ui.ctx()); }
        // Al detenerse un momento sobre una, o al apretar, se va preparando: así suena antes al cargarla.
        match over { Some(id) => { if self.x.yt_own.over.0 != id { self.x.yt_own.over = (id, Instant::now()); } let o = &self.x.yt_own.over; if o.1.elapsed() > Duration::from_millis(250) || ui.input(|i| i.pointer.any_down()) { let id = o.0.clone(); self.x.yt.prepare(&id); } else { ui.ctx().request_repaint_after(Duration::from_millis(260)); } } None => self.x.yt_own.over.0.clear() }
        if let Some(id) = stop { self.x.yt.cancel(&id); } if let Some((d, v)) = load { let t = self.youtube_payload(&v); self.load(d, t); } if let Some(video) = pick { self.pick(Pick::Youtube { video, deck: None }, ui.ctx()); }
    }

    /// Enlaza un archivo propio con el vídeo y, si se pidió, lo carga en el plato.
    pub fn link_youtube(&mut self, video: Video, deck: Option<usize>, p: PathBuf) {
        let root = library::Store::file().parent().map(PathBuf::from).unwrap_or_default(); if let Err(e) = self.x.yt.link(&root, &video.id, p.clone()) { self.status = format!("No se pudo guardar el enlace: {e}"); return; }
        if let Some(t) = self.youtube_track(&video) { let to = deck.map_or(To::List("YouTube".into()), |d| To::Deck(d, self.decks[d].ticket)); self.youtube_place(t, to); }
    }
}
