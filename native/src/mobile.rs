//! Interfaz táctil. La reproducción, el análisis y las salidas son los del motor nativo.
use crate::{
    library::{self, Event, Track, Workers},
    mixer::{Cmd, Shared},
    output::{self, Mode, Output},
    widgets::{CUES, mix, pal, set_look},
    youtube::{self, Link, Video, Youtube},
};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Ui, pos2, vec2};
use hz404_core::analysis::{HOP, Wave};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};
#[cfg(target_os = "android")]
use std::time::Instant;

const CHANNELS: [&str; 2] = ["A", "B"];
const TARGET: f32 = 44.0;
const SECONDS_PER_TURN: f64 = 1.8;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Mix,
    Sampler,
    Library,
    Youtube,
    Audio,
}

struct Deck {
    track: Option<Track>,
    wave: Option<Arc<Wave>>,
    samples: f64,
    cue: f64,
    request: u64,
    loading: bool,
    scratching: bool,
    touch_angle: Option<f32>,
    synced: bool,
    keylock: bool,
    pitch: f32,
    volume: f32,
    eq: [f32; 3],
    filter: f32,
    pfl: bool,
    loop_beats: Option<f64>,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            track: None, wave: None, samples: 0.0, cue: 0.0, request: 0, loading: false,
            scratching: false, touch_angle: None, synced: false, keylock: true, pitch: 0.0,
            volume: 1.0, eq: [0.5; 3], filter: 0.5, pfl: false, loop_beats: None,
        }
    }
}

pub struct Mobile {
    root: PathBuf,
    tracks: Vec<Track>,
    search: String,
    page: Page,
    active: usize,
    decks: [Deck; 2],
    cross: f32,
    master: f32,
    cue_vol: f32,
    pack: usize,
    padvol: f32,
    mode: Mode,
    sh: Arc<Shared>,
    out: Option<Output>,
    sr: u32,
    workers: Workers,
    importing: bool,
    status: String,
    youtube: Youtube,
    #[cfg(not(target_os = "android"))]
    import_rx: std::sync::mpsc::Receiver<Vec<PathBuf>>,
    #[cfg(not(target_os = "android"))]
    import_tx: std::sync::mpsc::Sender<Vec<PathBuf>>,
    #[cfg(target_os = "android")]
    android: crate::android::Android,
    #[cfg(target_os = "android")]
    poll_import_after: Instant,
    /// La canción de YouTube que se está bajando.
    #[cfg(target_os = "android")]
    fetch: Option<Fetch>,
}

#[cfg(target_os = "android")]
struct Fetch {
    id: String,
    deck: usize,
    ticket: u64,
    percent: i32,
    done: std::sync::mpsc::Receiver<Result<youtube::Fetched, String>>,
}

impl Mobile {
    pub fn new(
        ctx: &egui::Context,
        root: PathBuf,
        #[cfg(target_os = "android")] android: crate::android::Android,
    ) -> Self {
        set_look(ctx, 0, &[None; 4]);
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = vec2(6.0, 8.0);
            style.spacing.interact_size.y = TARGET;
            style.spacing.slider_width = 180.0;
            for (kind, font) in &mut style.text_styles {
                font.size = if *kind == egui::TextStyle::Heading { 19.0 } else { 13.0 };
            }
        });
        let sh = Shared::new();
        let mode: Mode = Arc::new(0.into());
        let (out, status) = match output::open(None, mode.clone(), sh.clone()) {
            Ok(out) => (Some(out), String::new()),
            Err(error) => (None, format!("Sin salida de audio. {error}")),
        };
        let sr = out.as_ref().map_or(48_000, |out| out.sr as u32);
        let workers = Self::workers(ctx, sr);
        let tracks = fs::read(root.join("biblioteca-movil.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        #[cfg(not(target_os = "android"))]
        let (import_tx, import_rx) = std::sync::mpsc::channel();
        sh.send(Cmd::Master(0.85));
        sh.send(Cmd::PadVol(0.7));
        let youtube = Youtube::new(&root);
        let mut app = Self {
            root, tracks, search: String::new(), page: Page::Mix, active: 0,
            decks: Default::default(), cross: 0.5, master: 0.85, cue_vol: 0.7, pack: 0, padvol: 0.7, mode,
            sh, out, sr, workers, importing: false, status, youtube,
            #[cfg(not(target_os = "android"))]
            import_rx,
            #[cfg(not(target_os = "android"))]
            import_tx,
            #[cfg(target_os = "android")]
            android,
            #[cfg(target_os = "android")]
            poll_import_after: Instant::now(),
            #[cfg(target_os = "android")]
            fetch: None,
        };
        app.tracks.retain(|t| t.path.is_file());
        #[cfg(target_os = "android")]
        app.scan_imports();
        app
    }

    fn workers(ctx: &egui::Context, sr: u32) -> Workers {
        let ctx = ctx.clone();
        Workers::new(sr, move || ctx.request_repaint())
    }

    fn save(&mut self) {
        let path = self.root.join("biblioteca-movil.json");
        let result = (|| -> std::io::Result<()> {
            fs::create_dir_all(&self.root)?;
            let temporary = path.with_extension("tmp");
            fs::write(&temporary, serde_json::to_vec(&self.tracks)?)?;
            fs::rename(temporary, path)
        })();
        if let Err(error) = result {
            self.status = format!("No se pudo guardar la biblioteca. {error}");
        }
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) -> usize {
        let mut added = 0;
        for path in paths {
            if self.tracks.iter().any(|t| t.path == path) || !library::is_audio(&path) {
                continue;
            }
            let Ok(meta) = path.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let (artist, title) = name.split_once(" - ").unwrap_or(("", &name));
            self.tracks.push(Track {
                title: title.to_owned(), artist: artist.to_owned(), path,
                size: meta.len(), added: library::now(), ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.tracks.sort_by_cached_key(|t| t.title.to_lowercase());
            self.save();
        }
        added
    }

    #[cfg(target_os = "android")]
    fn scan_imports(&mut self) -> usize {
        let paths = fs::read_dir(self.root.join("audio"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| fs::read_dir(entry.path()).ok())
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        self.add_paths(paths)
    }

    #[cfg(target_os = "android")]
    fn import(&mut self, _: &egui::Context) {
        let _ = fs::remove_file(self.root.join("import-result"));
        match self.android.pick(self.youtube.pending.is_none()) {
            Ok(()) => self.importing = true,
            Err(error) => self.status = format!("No se pudo abrir el selector. {error}"),
        }
    }

    #[cfg(not(target_os = "android"))]
    fn import(&mut self, ctx: &egui::Context) {
        self.importing = true;
        let ctx = ctx.clone();
        let tx = self.import_tx.clone();
        let one = self.youtube.pending.is_some();
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new()
                .set_title("Añadir audio")
                .add_filter("Audio", &library::EXT);
            let files = if one { dialog.pick_file().into_iter().collect() } else { dialog.pick_files().unwrap_or_default() };
            let _ = tx.send(files);
            ctx.request_repaint();
        });
    }

    fn poll_import(&mut self) {
        if !self.importing {
            return;
        }
        #[cfg(target_os = "android")]
        {
            let result = self.root.join("import-result");
            if let Ok(message) = fs::read_to_string(&result) {
                let _ = fs::remove_file(result);
                self.finish_import(serde_json::from_str(&message).unwrap_or_default(), message == "cancelled");
            }
        }
        #[cfg(not(target_os = "android"))]
        if let Ok(paths) = self.import_rx.try_recv() {
            let cancelled = paths.is_empty();
            self.finish_import(paths, cancelled);
        }
    }

    fn finish_import(&mut self, paths: Vec<PathBuf>, cancelled: bool) {
        self.importing = false;
        let link_path = if self.youtube.pending.is_some() { paths.first().cloned() } else { None };
        let added = self.add_paths(paths);
        if let Some(track) = link_path.and_then(|p| self.tracks.iter().find(|t| t.path == p).cloned()) {
            self.finish_youtube_link(track);
        } else {
            self.status = if cancelled { "Selección cancelada".into() }
                else if added == 0 { "No se encontró audio nuevo compatible.".into() }
                else { format!("Pistas añadidas · {added}") };
        }
    }

    #[cfg(target_os = "android")]
    fn poll_android(&mut self) {
        if Instant::now() < self.poll_import_after { return; }
        self.poll_import_after = Instant::now() + Duration::from_millis(if self.importing { 250 } else { 650 });
        self.poll_import();
        let shared = self.root.join("youtube-share");
        if let Ok(text) = fs::read_to_string(&shared) {
            let _ = fs::remove_file(shared);
            if let Some(id) = youtube::video_id(&text) {
                self.page = Page::Youtube;
                self.youtube.query = format!("https://www.youtube.com/watch?v={id}");
                self.show_youtube_id(id);
            }
        }
    }

    fn poll_tracks(&mut self) {
        while let Ok(event) = self.workers.events.try_recv() {
            match event {
                Event::Loaded(loaded) => {
                    let d = loaded.deck;
                    let deck = &mut self.decks[d];
                    if loaded.ticket != deck.request { continue; }
                    deck.loading = false;
                    deck.samples = loaded.pcm.l.len() as f64;
                    deck.cue = (loaded.track.first * self.sr as f64).clamp(0.0, deck.samples);
                    deck.loop_beats = None;
                    deck.wave = Some(loaded.wave);
                    self.sh.send(Cmd::Load(d, loaded.pcm, loaded.track.bpm, deck.cue));
                    if let Some(t) = self.tracks.iter_mut().find(|t| t.path == loaded.track.path) {
                        *t = loaded.track.clone();
                    }
                    self.status = format!("{} · plato {}", loaded.track.title, CHANNELS[d]);
                    deck.track = Some(loaded.track);
                    self.save();
                }
                Event::Failed(d, ticket, _, error) if self.decks[d].request == ticket => {
                    self.decks[d].loading = false;
                    self.status = format!("No se pudo cargar el plato {}. {error}", CHANNELS[d]);
                }
                _ => {}
            }
        }
        while self.sh.trash.pop().is_some() {}
    }

    fn load(&mut self, d: usize, t: Track) {
        if self.out.is_none() {
            self.status = "Abre Audio y conecta una salida antes de cargar la pista.".into();
            return;
        }
        if self.playing(d) {
            self.status = format!("Pausa el plato {} para cambiar su pista.", CHANNELS[d]);
            return;
        }
        let deck = &mut self.decks[d];
        deck.request += 1;
        deck.loading = true;
        self.workers.load(d, deck.request, t);
        self.active = d;
        self.page = Page::Mix;
    }

    fn playing(&self, d: usize) -> bool {
        self.sh.deck[d].playing.load(Relaxed)
    }

    fn pos(&self, d: usize) -> f64 {
        self.sh.pos(d, self.sr as f64).clamp(0.0, self.decks[d].samples)
    }

    fn play(&self, d: usize) {
        if self.decks[d].track.is_some() && !self.decks[d].loading {
            let on = !self.playing(d);
            self.sh.deck[d].playing.store(on, Relaxed);
            self.sh.send(Cmd::Play(d, on));
        }
    }

    fn set_loop(&mut self, d: usize, beats: f64) {
        let position = self.pos(d);
        let deck = &mut self.decks[d];
        let Some(track) = &deck.track else { return };
        if deck.loop_beats == Some(beats) && self.sh.deck[d].loop_s.get() >= 0.0 {
            deck.loop_beats = None;
            self.sh.send(Cmd::Loop(d, None));
        } else {
            let beat = 60.0 / track.bpm.max(1.0) * self.sr as f64;
            let first = track.first * self.sr as f64;
            let start = (first + ((position - first) / beat).floor() * beat).max(0.0);
            let end = (start + beats * beat).min(deck.samples);
            if end > start {
                deck.loop_beats = Some(beats);
                self.sh.send(Cmd::Loop(d, Some((start, end))));
            }
        }
    }

    fn cue(&mut self, d: usize) {
        let p = self.pos(d);
        if self.playing(d) {
            self.sh.send(Cmd::Play(d, false));
            self.sh.send(Cmd::Seek(d, self.decks[d].cue));
        } else {
            self.decks[d].cue = p;
        }
    }

    fn hotcue(&mut self, d: usize, i: usize) {
        let pos = self.pos(d);
        let deck = &mut self.decks[d];
        let Some(track) = &mut deck.track else { return };
        if let Some(time) = track.cues[i] {
            self.sh.send(Cmd::Seek(d, time * self.sr as f64));
            return;
        }
        track.cues[i] = Some(pos / self.sr as f64);
        if let Some(saved) = self.tracks.iter_mut().find(|t| t.path == track.path) {
            saved.cues = track.cues;
        }
        self.save();
    }

    fn sync(&mut self, d: usize) {
        if self.decks[1 - d].track.is_none() { return; }
        let on = !self.decks[d].synced;
        self.decks[d].synced = on;
        if on {
            self.decks[1 - d].synced = false;
            self.sh.send(Cmd::Sync(1 - d, false));
        }
        self.sh.send(Cmd::Sync(d, on));
    }

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("404 Hz").color(pal().col[0]));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                #[cfg(target_os = "android")]
                if ui.add_sized([96.0, TARGET], touch_button("Escritorio", false, pal().hot)).clicked() {
                    for d in 0..2 { self.release_scratch(d); }
                    if let Err(error) = self.android.open_desktop_remote() {
                        self.status = error;
                    }
                }
                let label = if self.out.is_some() {
                    format!("DSP {:.0} %", self.sh.load.get() * 100.0)
                } else { "Sin audio".into() };
                ui.label(RichText::new(label).color(pal().dim).monospace());
            });
        });
        // Cuatro pestañas que caben hasta en pantallas de 320 puntos.
        let tabs = [(Page::Mix, "Mezcla", 0.23), (Page::Sampler, "Sampler", 0.25), (Page::Library, "Biblioteca", 0.32), (Page::Audio, "Audio", 0.20)];
        let width = ui.available_width() - 3.0 * ui.spacing().item_spacing.x;
        ui.horizontal(|ui| {
            for (page, label, share) in tabs {
                let active = self.page == page || self.page == Page::Youtube && page == Page::Library;
                if ui.add_sized([width * share, TARGET], touch_button(label, active, pal().hot)).clicked() {
                    if page != Page::Mix { for d in 0..2 { self.release_scratch(d); } }
                    self.page = page;
                }
            }
        });
    }

    fn mix(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 560.0 && ui.available_width() > ui.available_height();
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x - 22.0).max(30.0);
            ui.spacing_mut().interact_size.y = 30.0;
            ui.spacing_mut().slider_width = width;
            ui.label(RichText::new("A").color(pal().col[0]));
            if ui.add(egui::Slider::new(&mut self.cross, 0.0..=1.0).show_value(false))
                .on_hover_text("Crossfader").changed() {
                self.sh.send(Cmd::Cross(self.cross));
            }
            ui.label(RichText::new("B").color(pal().col[1]));
        });
        egui::ScrollArea::vertical().id_salt("mesa-tactil").show(ui, |ui| {
            if wide {
                ui.columns(2, |columns| {
                    for (d, ui) in columns.iter_mut().enumerate() { self.deck_card(ui, d); }
                });
            } else {
                for d in 0..2 { self.deck_card(ui, d); }
            }
        });
    }

    fn wave(&mut self, ui: &mut Ui, d: usize) {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::click());
        if response.clicked() { self.active = d; }
        let color = pal().col[d];
        let painter = ui.painter();
        painter.rect_filled(rect, 5.0, pal().well);
        let plot = rect.shrink2(vec2(5.0, 3.0));
        painter.hline(plot.x_range(), plot.center().y, Stroke::new(1.0, pal().line));
        let deck = &self.decks[d];
        let Some(wave) = &deck.wave else { return };
        let count = wave.lo.len().min(wave.mi.len());
        if count == 0 || deck.samples <= 0.0 || plot.width() < 2.0 { return; }
        let position = self.pos(d);
        let visible = self.sr as f64 * 6.0;
        let begin = position - visible * 0.5;
        let columns = plot.width().ceil().min(1024.0) as usize;
        let line = Stroke::new(1.0, color);
        for x in 0..columns {
            let frac = x as f64 / columns as f64;
            let sample = begin + visible * frac;
            if sample < 0.0 { continue; }
            let index = (sample / HOP as f64) as usize;
            if index >= count { break; }
            let height = wave.lo[index].max(wave.mi[index]) as f32 / 255.0 * plot.height() / 2.0;
            let px = plot.left() + frac as f32 * plot.width();
            painter.line_segment([pos2(px, plot.center().y - height), pos2(px, plot.center().y + height)], line);
        }
        let cue = ((deck.cue - begin) / visible) as f32;
        if (0.0..=1.0).contains(&cue) { let mut m = egui::Mesh::default(); crate::widgets::cue_line(&mut m, plot.left() + cue * plot.width(), plot, 4.0); painter.add(egui::Shape::mesh(m)); }
        painter.line_segment([plot.center_top(), plot.center_bottom()], Stroke::new(1.0, pal().ink));
    }

    fn deck_card(&mut self, ui: &mut Ui, d: usize) {
        let color = pal().col[d];
        let loaded = self.decks[d].track.is_some() && !self.decks[d].loading;
        let edge = if self.active == d { mix(pal().line, color, 0.35) } else { pal().line };
        egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, edge))
            .corner_radius(10).inner_margin(8).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.spacing_mut().interact_size.y = 22.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Plato {}", CHANNELS[d])).strong().color(color));
                let title = if self.decks[d].loading { "Cargando…" }
                    else { self.decks[d].track.as_ref().map_or("Sin pista", |t| &t.title) };
                ui.add(egui::Label::new(title).truncate());
            });
            if let Some(track) = self.decks[d].track.as_ref() {
                let rate = self.sh.deck[d].rate.get().max(0.01);
                let elapsed = time(self.pos(d) / self.sr as f64);
                let meta = format!("{elapsed} / {}   {:.1} BPM  {}", time(track.dur), track.bpm * rate, track.key);
                ui.add(egui::Label::new(RichText::new(meta).size(11.0).color(pal().dim)).truncate());
            }
            self.wave(ui, d);
            let diameter = (ui.available_width() * 0.43).clamp(84.0, 150.0);
            ui.horizontal(|ui| {
                self.platter(ui, d, loaded, diameter);
                ui.vertical(|ui| {
                    ui.add_space(((diameter - 2.0 * TARGET - ui.spacing().item_spacing.y) / 2.0).max(0.0));
                    ui.columns(2, |c| {
                        let playing = self.playing(d);
                        if touch(&mut c[0], if playing { "Pausa" } else { "Play" }, playing, color, loaded).clicked() {
                            self.play(d);
                        }
                        if touch(&mut c[1], "Cue", false, color, loaded).clicked() { self.cue(d); }
                    });
                    if touch(ui, "Cargar pista", false, color, !self.playing(d)).clicked() {
                        self.active = d;
                        self.page = Page::Library;
                    }
                });
            });
            egui::CollapsingHeader::new("Controles del plato").id_salt(d).show(ui, |ui| {
                self.deck_controls(ui, d, color, loaded);
            });
        });
    }

    fn deck_controls(&mut self, ui: &mut Ui, d: usize, color: Color32, loaded: bool) {
        ui.columns(3, |c| {
            if touch(&mut c[0], "Sync", self.decks[d].synced, color,
                loaded && self.decks[1 - d].track.is_some()).clicked() { self.sync(d); }
            let can_monitor = loaded && self.mode.load(Relaxed) == 2;
            if touch(&mut c[1], "Audífonos", self.decks[d].pfl, color, can_monitor).clicked() {
                self.decks[d].pfl = !self.decks[d].pfl;
                self.sh.send(Cmd::Pfl(d, self.decks[d].pfl));
            }
            if touch(&mut c[2], "Bloq. tono", self.decks[d].keylock, color, loaded).clicked() {
                self.decks[d].keylock = !self.decks[d].keylock;
                self.sh.send(Cmd::KeyLock(d, self.decks[d].keylock));
            }
        });
        ui.columns(3, |c| {
            for (i, beats) in [2.0, 4.0, 8.0].into_iter().enumerate() {
                let selected = self.decks[d].loop_beats == Some(beats) && self.sh.deck[d].loop_s.get() >= 0.0;
                if touch(&mut c[i], &format!("Loop {beats:.0}"), selected, color, loaded).clicked() {
                    self.set_loop(d, beats);
                }
            }
        });
        for row in 0..2 {
            ui.columns(4, |c| {
                for (i, ui) in c.iter_mut().enumerate() {
                    let slot = row * 4 + i;
                    let set = self.decks[d].track.as_ref().is_some_and(|t| t.cues[slot].is_some());
                    if touch(ui, &format!("Cue {}", slot + 1), set, CUES[slot], loaded).clicked() {
                        self.hotcue(d, slot);
                    }
                }
            });
        }
        egui::CollapsingHeader::new("Tempo y canal").id_salt(d).show(ui, |ui| {
            let deck = &mut self.decks[d];
            if slider(ui, "Tempo %", &mut deck.pitch, -8.0..=8.0) {
                if deck.synced { deck.synced = false; self.sh.send(Cmd::Sync(d, false)); }
                self.sh.send(Cmd::Pitch(d, deck.pitch as f64 / 100.0));
            }
            if slider(ui, "Volumen", &mut deck.volume, 0.0..=1.0) { self.sh.send(Cmd::Vol(d, deck.volume)); }
            if slider(ui, "Filtro", &mut deck.filter, 0.0..=1.0) { self.sh.send(Cmd::Filter(d, deck.filter)); }
            for (i, label) in ["Graves", "Medios", "Agudos"].into_iter().enumerate() {
                if slider(ui, label, &mut deck.eq[i], 0.0..=1.0) { self.sh.send(Cmd::Eq(d, i, deck.eq[i])); }
            }
        });
    }

    fn platter(&mut self, ui: &mut Ui, d: usize, loaded: bool, diameter: f32) {
        let sense = if loaded { Sense::drag() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), sense);
        let center = rect.center();
        let radius = diameter / 2.0 - 2.0;
        if response.dragged() && let Some(pointer) = response.interact_pointer_pos() {
            let offset = pointer - center;
            let angle = (offset.length() >= radius * 0.22).then(|| offset.angle());
            let deck = &mut self.decks[d];
            if !deck.scratching && angle.is_some() && offset.length() <= radius {
                deck.scratching = true;
                self.sh.send(Cmd::Scratch(d, true));
            } else if deck.scratching && let (Some(before), Some(now)) = (deck.touch_angle, angle) {
                let frames = turns_between(before, now) * self.sr as f64 * SECONDS_PER_TURN;
                if frames.abs() >= 1.0 { self.sh.send(Cmd::Drag(d, frames)); }
            }
            deck.touch_angle = angle;
        } else {
            self.release_scratch(d);
        }

        let deck = &self.decks[d];
        let frames = self.pos(d);
        let seconds = frames / self.sr as f64;
        let progress = if loaded && deck.samples > 0.0 {
            (frames / deck.samples).clamp(0.0, 1.0) as f32
        } else { 0.0 };
        let beat = deck.track.as_ref().filter(|t| loaded && t.bpm > 0.0).map(|t|
            ((seconds - t.first) * t.bpm / 60.0).floor().rem_euclid(4.0) as usize);
        let color = pal().col[d];
        crate::widgets::jog(ui, center, radius, loaded, progress, seconds, beat, deck.scratching, color);
        let edge = if deck.scratching { color } else { mix(pal().line, color, 0.45) };
        ui.painter().circle_stroke(center, radius, Stroke::new(1.5, edge));
        let groove = mix(pal().well, pal().line, 0.4);
        for factor in [0.45, 0.53, 0.61, 0.69, 0.77] {
            ui.painter().circle_stroke(center, radius * factor, Stroke::new(0.7, groove));
        }
    }

    fn release_scratch(&mut self, d: usize) {
        self.decks[d].touch_angle = None;
        if self.decks[d].scratching {
            self.decks[d].scratching = false;
            self.sh.send(Cmd::Scratch(d, false));
        }
    }

    fn library(&mut self, ui: &mut Ui) {
        ui.columns(2, |c| {
            let label = if self.importing { "Importando…" } else { "Añadir audio" };
            if touch(&mut c[0], label, false, pal().hot, !self.importing).clicked() {
                self.import(c[0].ctx());
            }
            let linking = self.youtube.pending.is_some();
            if touch(&mut c[1], if linking { "Cancelar vínculo" } else { "YouTube" }, false, pal().col[0], !self.importing).clicked() {
                self.youtube.pending = None;
                self.page = Page::Youtube;
            }
        });
        if let Some(link) = &self.youtube.pending {
            ui.label(RichText::new(format!("Vincular al plato {}", CHANNELS[link.deck])).strong());
            ui.add(egui::Label::new(&link.video.title).truncate());
            ui.weak("Elige una pista de tu biblioteca o añade el archivo de audio.");
        } else {
            ui.columns(2, |c| {
                for (d, ui) in c.iter_mut().enumerate() {
                    if touch(ui, &format!("Cargar en {}", CHANNELS[d]), self.active == d,
                        pal().col[d], true).clicked() { self.active = d; }
                }
            });
        }
        ui.add_sized([ui.available_width(), TARGET],
            egui::TextEdit::singleline(&mut self.search).hint_text("Buscar título, artista o BPM"));
        let filtered: Vec<&Track> = self.tracks.iter().filter(|t| library::matches(t, &self.search)).collect();
        if self.tracks.is_empty() {
            ui.weak("Añade archivos de audio del dispositivo para empezar.");
        } else if filtered.is_empty() {
            ui.weak("Sin coincidencias");
        }
        let mut chosen = None;
        egui::ScrollArea::vertical().id_salt("pistas-tactiles").show_rows(ui, 52.0, filtered.len(), |ui, rows| {
            for index in rows {
                let track = filtered[index];
                let (area, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                ui.painter().rect_filled(area, 5.0, if hit.hovered() { pal().key } else { pal().panel });
                let width = (area.width() - 20.0).max(8.0);
                crate::widgets::text(ui, area.left_top() + vec2(10.0, 14.0), egui::Align2::LEFT_CENTER,
                    &track.title, egui::FontId::proportional(14.0), pal().ink, width);
                let info = if track.bpm > 0.0 { format!("{} · {:.1} BPM", track.artist, track.bpm) } else { track.artist.clone() };
                crate::widgets::text(ui, area.left_top() + vec2(10.0, 34.0), egui::Align2::LEFT_CENTER,
                    &info, egui::FontId::proportional(11.0), pal().dim, width);
                if hit.clicked() && !self.importing { chosen = Some(track.clone()); }
            }
        });
        if let Some(track) = chosen {
            if self.youtube.pending.is_some() { self.finish_youtube_link(track); }
            else { self.load(self.active, track); }
        }
    }

    fn show_youtube_id(&mut self, id: String) {
        let title = self.youtube.local(&id)
            .and_then(|path| self.tracks.iter().find(|t| t.path == path))
            .map(|track| track.title.clone());
        self.youtube.show_video(id, title);
    }

    fn youtube_search(&mut self, ctx: &egui::Context) {
        let query = self.youtube.query.trim().to_owned();
        if query.is_empty() { return; }
        if let Some(id) = youtube::video_id(&query) {
            self.show_youtube_id(id);
            return;
        }
        if query.len() > 500 || query.contains("://") {
            self.youtube.note = "Escribe un título o pega un enlace válido de YouTube.".into();
            return;
        }
        let ctx = ctx.clone();
        #[cfg(target_os = "android")]
        let search = {
            let android = self.android.clone();
            move |query: &str, _: &str, start: usize| {
                let rows = android.search(query, start + youtube::PAGE)?;
                Ok(if start > 0 { rows.into_iter().skip(start).collect() } else { rows })
            }
        };
        #[cfg(not(target_os = "android"))]
        let search = youtube::search_with_ytdlp;
        self.youtube.begin_search(query, search, move || ctx.request_repaint());
    }

    /// Pide más resultados debajo de los que ya se ven.
    fn youtube_more(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        #[cfg(target_os = "android")]
        let search = {
            let android = self.android.clone();
            move |query: &str, _: &str, start: usize| {
                let rows = android.search(query, start + youtube::PAGE)?;
                Ok(if start > 0 { rows.into_iter().skip(start).collect() } else { rows })
            }
        };
        #[cfg(not(target_os = "android"))]
        let search = youtube::search_with_ytdlp;
        self.youtube.load_more(search, move || ctx.request_repaint());
    }

    fn select_youtube(&mut self, d: usize, video: Video) {
        if self.importing { return; }
        let track = self.youtube.local(&video.id)
            .and_then(|path| self.tracks.iter().find(|t| t.path == path && t.path.is_file()))
            .cloned();
        if let Some(track) = track {
            self.load(d, track);
        } else {
            #[cfg(target_os = "android")]
            self.fetch_youtube(d, video);
            #[cfg(not(target_os = "android"))]
            self.link_youtube(d, video);
        }
    }

    #[cfg(target_os = "android")]
    fn fetch_youtube(&mut self, d: usize, video: Video) {
        if self.fetch.is_some() {
            self.youtube.note = "Espera a que termine la canción que se está bajando.".into();
            return;
        }
        let (tx, done) = std::sync::mpsc::channel();
        let (android, id) = (self.android.clone(), video.id.clone());
        std::thread::spawn(move || { let _ = tx.send(android.fetch(&id)); });
        self.youtube.note = String::new();
        self.fetch = Some(Fetch { id: video.id, deck: d, ticket: self.decks[d].request, percent: 0, done });
    }

    #[cfg(target_os = "android")]
    fn poll_fetch(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        let Some(fetch) = &mut self.fetch else { return };
        let result = match fetch.done.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                fetch.percent = self.android.percent();
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("La descarga se detuvo.".into()),
        };
        let Some(fetch) = self.fetch.take() else { return };
        let song = match result {
            Ok(song) => song,
            Err(reason) => { self.youtube.note = reason; return; }
        };
        self.add_paths(vec![song.path.clone()]);
        let Some(track) = self.tracks.iter_mut().find(|t| t.path == song.path) else { return };
        track.title = song.title;
        track.artist = song.artist;
        let track = track.clone();
        self.save();
        if let Err(error) = self.youtube.link(&self.root, &fetch.id, song.path) {
            eprintln!("404 Hz: {error}");
        }
        if self.playing(fetch.deck) || self.decks[fetch.deck].request != fetch.ticket {
            self.youtube.note = format!("{} está en tu biblioteca.", track.title);
        } else {
            self.load(fetch.deck, track);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn link_youtube(&mut self, d: usize, video: Video) {
        {
            self.youtube.pending = Some(Link { video, deck: d, ticket: self.decks[d].request });
            self.search.clear();
            self.page = Page::Library;
        }
    }

    fn finish_youtube_link(&mut self, track: Track) {
        let Some(link) = self.youtube.pending.take() else { return };
        match self.youtube.link(&self.root, &link.video.id, track.path.clone()) {
            Ok(()) => {
                self.status = format!("{} vinculada.", track.title);
                if self.decks[link.deck].request == link.ticket && !self.playing(link.deck) {
                    self.load(link.deck, track);
                }
                if self.page != Page::Mix { self.page = Page::Youtube; }
            }
            Err(error) => {
                self.status = format!("No se pudo guardar el vínculo. {error}");
                self.youtube.pending = Some(link);
            }
        }
    }

    fn youtube(&mut self, ui: &mut Ui) {
        let mut selected = None;
        let ctx = ui.ctx().clone();
        ui.columns(2, |columns| {
            if touch(&mut columns[0], "Archivos", false, pal().hot, true).clicked() { self.page = Page::Library; }
            if touch(&mut columns[1], if self.youtube.busy { "Buscando…" } else { "Buscar" }, false,
                pal().col[0], !self.youtube.busy).clicked() { self.youtube_search(&ctx); }
        });
        let field = ui.add_sized([ui.available_width(), TARGET],
            egui::TextEdit::singleline(&mut self.youtube.query).hint_text("Canción o enlace de YouTube"));
        if !self.youtube.busy && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.youtube_search(ui.ctx());
        }
        #[cfg(target_os = "android")]
        if self.youtube.rows.is_empty() && !self.youtube.busy {
            ui.weak("Busca canciones y cárgalas sin salir de la app.");
        }
        if !self.youtube.note.is_empty() { ui.weak(&self.youtube.note); }
        if !self.youtube.rows.is_empty() {
            ui.columns(2, |columns| {
                for (d, ui) in columns.iter_mut().enumerate() {
                    let zone = touch(ui, &format!("Suelta en {}", CHANNELS[d]), false, pal().col[d], !self.importing);
                    if let Some(video) = zone.dnd_release_payload::<Video>() { selected = Some((d, (*video).clone())); }
                }
            });
        }
        let mut more = false;
        egui::ScrollArea::vertical().id_salt("youtube-resultados").show(ui, |ui| {
            for result in &self.youtube.rows {
                ui.add(egui::Label::new(RichText::new(&result.title).strong()).truncate());
                let linked = self.youtube.local(&result.id).is_some_and(|path| path.is_file());
                #[cfg(target_os = "android")]
                let state = match &self.fetch {
                    Some(fetch) if fetch.id == result.id => format!("Bajando {} %", fetch.percent),
                    _ if linked => "En tu biblioteca".into(),
                    _ if result.dur > 0 => time(result.dur as f64),
                    _ => "Toca A o B para cargarlo".into(),
                };
                #[cfg(not(target_os = "android"))]
                let state = if linked { "Audio vinculado" } else { "Vincula audio local" };
                ui.add(egui::Label::new(RichText::new(format!("{state} · {}", result.channel)).weak()).truncate());
                ui.columns(3, |columns| {
                    for d in 0..2 {
                        if touch(&mut columns[d], CHANNELS[d], false, pal().col[d], !self.importing).clicked() {
                            selected = Some((d, result.clone()));
                        }
                    }
                    let ui = &mut columns[2];
                    let mode = egui::Button::new("Arrastrar").sense(Sense::drag()).min_size(vec2(ui.available_width(), TARGET));
                    ui.add_enabled(!self.importing, mode).dnd_set_drag_payload(result.clone());
                });
                ui.separator();
            }
            if !self.youtube.rows.is_empty() && (self.youtube.more || self.youtube.more_busy || !self.youtube.more_note.is_empty()) {
                ui.add_space(4.0);
                let (label, ready) = if self.youtube.more_busy {
                    ("Cargando más resultados…".to_owned(), false)
                } else if !self.youtube.more_note.is_empty() {
                    (format!("{} · Toca para reintentar", self.youtube.more_note), true)
                } else {
                    ("Cargar más resultados".to_owned(), self.youtube.more)
                };
                if ready {
                    let resp = touch(ui, &label, false, pal().hot, true);
                    let near = resp.rect.top() <= ui.clip_rect().bottom() + 140.0;
                    if resp.clicked() || (near && self.youtube.more_note.is_empty()) { more = true; }
                } else {
                    ui.add_enabled(false, touch_button(&label, false, pal().hot).min_size(vec2(ui.available_width(), TARGET)));
                }
            }
        });
        if more { self.youtube_more(&ctx); }
        if let Some((d, video)) = selected { self.select_youtube(d, video); }
    }

    fn audio(&mut self, ui: &mut Ui) {
        if let Some(out) = &self.out {
            ui.label(RichText::new(&out.name).strong());
            ui.weak(format!("{} Hz · {} canales", self.sr, out.channels));
            if out.latency_ms > 0.0 { ui.weak(format!("Búfer solicitado · {:.1} ms", out.latency_ms)); }
            if slider(ui, "Master", &mut self.master, 0.0..=1.0) { self.sh.send(Cmd::Master(self.master)); }
            if slider(ui, "Nivel de audífonos", &mut self.cue_vol, 0.0..=1.0) { self.sh.send(Cmd::CueVol(self.cue_vol)); }
            if out.channels >= 2 {
                let on = self.mode.load(Relaxed) == 2;
                if touch(ui, if on { "Divisor estéreo activo" } else { "Usar divisor estéreo" }, on,
                    pal().hot, true).clicked() { self.mode.store(if on { 0 } else { 2 }, Relaxed); }
                ui.weak("Con el divisor, el master va por el canal izquierdo y la preescucha por el derecho.");
            }
        } else if touch(ui, "Reintentar salida de audio", false, pal().hot, true).clicked() {
            match output::open(None, self.mode.clone(), self.sh.clone()) {
                Ok(out) => {
                    self.sr = out.sr as u32;
                    self.workers = Self::workers(ui.ctx(), self.sr);
                    self.out = Some(out);
                    self.status.clear();
                }
                Err(error) => self.status = format!("No hay salida de audio. {error}"),
            }
        }
    }
    fn draw(&mut self, ui: &mut Ui) {
        #[cfg(target_os = "android")]
        self.poll_android();
        #[cfg(not(target_os = "android"))]
        self.poll_import();
        self.youtube.poll();
        #[cfg(target_os = "android")]
        self.poll_fetch(ui.ctx());
        self.poll_tracks();
        let moving = (0..2).any(|d| self.playing(d) || self.decks[d].scratching);
        let pending = self.importing || self.decks.iter().any(|d| d.loading);
        self.top(ui);
        if !self.status.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.status).color(pal().dim).size(11.0)).truncate());
        }
        let page = self.page;
        if page != Page::Mix { for d in 0..2 { self.release_scratch(d); } }
        ui.add_space(2.0);
        match page {
            Page::Mix => self.mix(ui),
            Page::Sampler => self.sampler(ui),
            Page::Library => self.library(ui),
            Page::Youtube => self.youtube(ui),
            Page::Audio => {
                egui::ScrollArea::vertical().id_salt("audio-tactil").show(ui, |ui| self.audio(ui));
            }
        }
        if moving && page == Page::Mix {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        } else if pending {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        #[cfg(target_os = "android")]
        ui.ctx().request_repaint_after(Duration::from_millis(650));
    }
}

impl eframe::App for Mobile {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let margin = egui::Margin::symmetric(7, 4);
        #[cfg(target_os = "android")]
        let margin = {
            let rect = self.android.0.content_rect();
            let scale = ui.ctx().pixels_per_point();
            let surface = ui.ctx().viewport_rect().size() * scale;
            let points = |pixels: f32| (pixels / scale).round().clamp(0.0, 100.0) as i8;
            if rect.right > rect.left && rect.bottom > rect.top
                && rect.right as f32 <= surface.x + 1.0 && rect.bottom as f32 <= surface.y + 1.0 {
                egui::Margin {
                    left: margin.left + points(rect.left as f32),
                    top: margin.top + points(rect.top as f32),
                    right: margin.right + points(surface.x - rect.right as f32),
                    bottom: margin.bottom + points(surface.y - rect.bottom as f32),
                }
            } else {
                margin
            }
        };
        egui::Frame::new().inner_margin(margin).show(ui, |ui| self.draw(ui));
    }
}

fn touch(ui: &mut Ui, text: &str, active: bool, color: Color32, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, touch_button(text, active, color).min_size(vec2(ui.available_width(), TARGET)))
}

fn touch_button(text: &str, active: bool, color: Color32) -> egui::Button<'_> {
    let ink = if active { pal().well } else { pal().ink };
    egui::Button::new(RichText::new(text).color(ink).size(12.0))
        .fill(if active { color } else { pal().panel })
        .stroke(Stroke::new(1.0, if active { color } else { pal().line }))
}

fn slider(ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.label(RichText::new(name).color(pal().dim));
    let width = ui.available_width().max(64.0);
    ui.spacing_mut().slider_width = width;
    ui.add_sized([width, 40.0], egui::Slider::new(value, range).show_value(false)).changed()
}

fn time(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn turns_between(before: f32, now: f32) -> f64 {
    use std::f32::consts::{PI, TAU};
    ((now - before + PI).rem_euclid(TAU) - PI) as f64 / TAU as f64
}

impl Mobile {
    fn sampler(&mut self, ui: &mut Ui) {
        let count = crate::dsp::PACKS.len();
        let pack = self.pack % count;
        let (name, desc, pads) = crate::dsp::PACKS[pack];
        ui.horizontal(|ui| {
            if ui.add_sized([TARGET, TARGET], touch_button("‹", false, pal().hot)).clicked() {
                self.pack = (pack + count - 1) % count;
            }
            let center_w = (ui.available_width() - TARGET * 2.0 - 80.0).max(80.0);
            ui.allocate_ui_with_layout(vec2(center_w, TARGET), egui::Layout::centered_and_justified(egui::Direction::TopDown), |ui| {
                ui.label(RichText::new(name).color(pal().ink).size(15.0).strong());
            });
            if ui.add_sized([TARGET, TARGET], touch_button("›", false, pal().hot)).clicked() {
                self.pack = (pack + 1) % count;
            }
            if ui.add_sized([72.0, TARGET], touch_button("Parar", false, pal().hot)).clicked() {
                self.sh.send(Cmd::StopPads);
            }
        });
        ui.label(RichText::new(desc).color(pal().dim).size(11.5));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Volumen").color(pal().dim).size(12.5));
            let mut v = self.padvol;
            if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                self.padvol = v;
                self.sh.send(Cmd::PadVol(v));
            }
            ui.label(RichText::new(format!("{:.0}%", self.padvol * 100.0)).color(pal().ink).size(12.0));
        });
        ui.add_space(8.0);
        let gap = 8.0;
        let col_w = ((ui.available_width() - gap) / 2.0).max(80.0);
        let pad_h = 56.0;
        egui::ScrollArea::vertical().id_salt("sampler-tactil").show(ui, |ui| {
            for row in 0..4 {
                ui.horizontal(|ui| {
                    for col in 0..2 {
                        let i = row * 2 + col;
                        if let Some(label) = pads.get(i)
                            && ui.add_sized([col_w, pad_h], touch_button(label, false, pal().hot)
                                .sense(Sense::click_and_drag())).is_pointer_button_down_on()
                            && ui.input(|input| input.pointer.any_pressed()) {
                            // Suena al tocar, no al levantar el dedo.
                            self.sh.send(Cmd::Pad(crate::dsp::BLOCKS[pack] * 8 + i));
                        }
                    }
                });
                ui.add_space(gap);
            }
        });
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn platter_drag_crosses_the_angle_boundary_without_jumping() {
        let angle = 179.0_f32.to_radians();
        assert!((turns_between(angle, -angle) - 2.0 / 360.0).abs() < 1e-6);
        assert!((turns_between(-angle, angle) + 2.0 / 360.0).abs() < 1e-6);
    }

    #[test]
    fn mobile_draws_portrait_and_landscape() {
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let mut app = Mobile::new(&ctx, PathBuf::new());
        app.youtube.show_video("xA_bcdE012-".into(), None);
        for size in [vec2(320.0, 640.0), vec2(780.0, 390.0)] {
            for page in [Page::Mix, Page::Sampler, Page::Library, Page::Youtube, Page::Audio] {
                app.page = page;
                let output = ctx.run_ui(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                }, |ui| app.draw(ui));
                assert!(!output.shapes.is_empty());
                assert!(output.shapes.iter().all(|s| s.clip_rect.is_positive()));
            }
        }
    }

    #[test]
    fn a_pad_sounds_when_touched() {
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let mut app = Mobile::new(&ctx, PathBuf::new());
        app.out = None;
        app.sh = Shared::new();
        app.page = Page::Sampler;
        let mut frame = |app: &mut Mobile, events: Vec<egui::Event>| {
            let _ = ctx.run_ui(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 640.0))),
                events, ..Default::default()
            }, |ui| app.draw(ui));
        };
        let at = pos2(80.0, 300.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default(),
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![egui::Event::PointerMoved(at)]);
        let pads = |app: &Mobile| {
            let mut n = 0;
            while let Some(c) = app.sh.cmds.pop() { if matches!(c, Cmd::Pad(_)) { n += 1; } }
            n
        };
        assert_eq!(pads(&app), 0);
        frame(&mut app, vec![button(true)]);
        assert_eq!(pads(&app), 1);
        frame(&mut app, vec![]);
        frame(&mut app, vec![button(false)]);
        assert_eq!(pads(&app), 0);
    }
}
