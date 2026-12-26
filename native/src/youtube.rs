//! Metadatos de YouTube y vínculos a archivos de la biblioteca local.
use serde::Deserialize;
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
    /// Segundos; 0 si no se sabe.
    pub dur: u32,
    /// Publicado con licencia Creative Commons.
    pub free: bool,
    /// Versión original, no una versión de otra persona.
    pub orig: bool,
}

pub struct Link {
    pub video: Video,
    pub deck: usize,
    pub ticket: u64,
}

type SearchResult = (u64, String, Result<Vec<Video>, String>);

pub struct Youtube {
    pub query: String,
    pub key: String,
    pub rows: Vec<Video>,
    pub pending: Option<Link>,
    pub note: String,
    pub busy: bool,
    #[cfg(not(target_os = "android"))]
    pub jobs: HashMap<String, Job>,
    links: HashMap<String, PathBuf>,
    cache: VecDeque<(String, Instant, Vec<Video>)>,
    serial: u64,
    results: (mpsc::Sender<SearchResult>, mpsc::Receiver<SearchResult>),
}

impl Youtube {
    pub fn new(root: &Path) -> Self {
        let links = fs::read(root.join("youtube-local.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            query: String::new(),
            key: String::new(),
            rows: Vec::new(),
            pending: None,
            note: String::new(),
            busy: false,
            #[cfg(not(target_os = "android"))]
            jobs: HashMap::new(),
            links,
            cache: VecDeque::new(),
            serial: 0,
            results: mpsc::channel(),
        }
    }

    pub fn local(&self, id: &str) -> Option<&Path> {
        self.links.get(id).map(PathBuf::as_path)
    }

    pub fn link(&mut self, root: &Path, id: &str, path: PathBuf) -> std::io::Result<()> {
        if !valid_id(id) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "ID de YouTube inválido"));
        }
        let mut links = self.links.clone();
        links.insert(id.to_owned(), path);
        fs::create_dir_all(root)?;
        let staging = root.join("youtube-local.tmp");
        fs::write(&staging, serde_json::to_vec(&links)?)?;
        fs::rename(staging, root.join("youtube-local.json"))?;
        self.links = links;
        Ok(())
    }

    pub fn show_video(&mut self, id: String, local_title: Option<String>) {
        self.serial += 1;
        self.busy = false;
        self.rows = vec![Video {
            title: local_title.unwrap_or_else(|| "Vídeo de YouTube".into()),
            id: id.clone(),
            channel: id,
            ..Default::default()
        }];
        self.note = String::new();
    }

    pub fn begin_search(&mut self, query: String, search: impl FnOnce(&str, &str) -> Result<Vec<Video>, String> + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        self.serial += 1;
        self.cache.retain(|(_, time, _)| time.elapsed() < Duration::from_secs(300));
        if let Some((_, _, cached)) = self.cache.iter().find(|(q, _, _)| q == &query) {
            self.rows = cached.clone();
            self.busy = false;
            self.note = result_note(&self.rows).into();
            return;
        }

        self.rows.clear();
        self.busy = true;
        self.note = "Buscando…".into();
        let serial = self.serial;
        let tx = self.results.0.clone();
        let key = self.key.trim().to_owned();
        std::thread::spawn(move || {
            let value = search(&query, &key);
            let _ = tx.send((serial, query, value));
            wake();
        });
    }

    pub fn poll(&mut self) {
        while let Ok((serial, query, result)) = self.results.1.try_recv() {
            if serial != self.serial {
                continue;
            }
            self.busy = false;
            match result {
                Ok(rows) => {
                    self.note = result_note(&rows).into();
                    self.cache.push_back((query, Instant::now(), rows.clone()));
                    if self.cache.len() > 20 {
                        self.cache.pop_front();
                    }
                    self.rows = rows;
                }
                Err(error) => self.note = error,
            }
        }
    }
}

fn result_note(rows: &[Video]) -> &'static str {
    if rows.is_empty() { "Sin resultados." } else if cfg!(target_os = "android") { "Toca A o B para cargar la canción en ese plato." } else { "Arrastra una canción a un plato." }
}

fn valid_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn video_id(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|word| {
        let url = Url::parse(word.trim_matches(['(', ')', '<', '>', '"', '[', ']', ','])).ok()?;
        if !matches!(url.scheme(), "https" | "http") || !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        let mut path = url.path_segments()?;
        let first = path.next()?;
        let id = match url.host_str()? {
            "youtu.be" => first.to_owned(),
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => match first {
                "watch" => url.query_pairs().find(|(key, _)| key == "v")?.1.into_owned(),
                "shorts" | "live" | "embed" => path.next()?.to_owned(),
                _ => return None,
            },
            _ => return None,
        };
        valid_id(&id).then_some(id)
    })
}

/// Una canción recién bajada en el teléfono.
#[cfg(any(target_os = "android", test))]
#[derive(Debug, Deserialize)]
pub struct Fetched { pub path: PathBuf, pub title: String, pub artist: String }

#[cfg(any(target_os = "android", test))]
pub fn parse_fetched(text: &str) -> Result<Fetched, String> {
    serde_json::from_str(text).map_err(|_| "No se pudo leer la descarga.".into())
}

/// Resultados de la búsqueda del teléfono: todos se pueden cargar.
#[cfg(any(target_os = "android", test))]
pub fn parse_rows(text: &str) -> Result<Vec<Video>, String> {
    #[derive(Deserialize)]
    struct Row { id: String, title: String, channel: String, dur: u32 }
    let rows: Vec<Row> = serde_json::from_str(text).map_err(|_| "YouTube devolvió resultados que no se pueden leer.".to_owned())?;
    Ok(rows.into_iter().filter(|r| valid_id(&r.id))
        .map(|r| Video { id: r.id, title: r.title, channel: r.channel, dur: r.dur, free: true, orig: false }).filter(is_song).collect())
}

#[cfg(not(target_os = "android"))]
pub use desktop::{look_up, online, search_with_ytdlp, Job};
#[cfg(not(target_os = "android"))]
mod desktop {
    //! Búsqueda y descarga con yt-dlp.
    use super::*;
    use crate::app::To;
    use std::{io::{BufRead, BufReader, Read}, process::{Command, Stdio}, sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}}};
    /// Un plato guarda la canción entera en memoria: media hora es el tope razonable.
    const LONGEST: u32 = 1800;
    const MISSING: &str = "Falta yt-dlp. Instálalo para usar YouTube.";

    #[derive(Deserialize)]
    struct Item { id: String, title: Option<String>, channel: Option<String>, uploader: Option<String>, duration: Option<f64>, license: Option<String> }
    impl Item { fn video(self, free: bool) -> Video { Video { orig: false, free: free || self.license.is_some_and(|l| l.contains("Creative Commons")), title: self.title.map(|t| readable(&t)).filter(|t| !t.is_empty()).unwrap_or_else(|| self.id.clone()), id: self.id, channel: self.channel.or(self.uploader).map(|c| readable(&c)).unwrap_or_default(), dur: self.duration.unwrap_or(0.0) as u32 } } }
    #[derive(Deserialize)]
    struct Page { entries: Vec<Option<Item>> }

    /// Sin emojis: la letra de la app no los tiene.
    fn readable(s: &str) -> String { s.chars().filter(|c| !matches!(*c as u32, 0x1F000.. | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x200B..=0x200F)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") }

    const OFFLINE: &str = "Sin internet. YouTube lo necesita; la música de tu computadora sigue funcionando.";
    /// ¿Se llega a YouTube desde este equipo?
    pub fn online() -> bool { use std::net::ToSocketAddrs; let host = std::env::var("HZ404_NET").unwrap_or_else(|_| "www.youtube.com:443".into()); host.to_socket_addrs().is_ok_and(|mut l| l.any(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())) }

    fn tool() -> Command {
        #[allow(unused_mut)] let mut c = Command::new(std::env::var_os("HZ404_YTDLP").unwrap_or_else(|| "yt-dlp".into()));
        #[cfg(windows)] std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        c.args(["--ignore-config", "--no-warnings", "--socket-timeout", "10"]).stdin(Stdio::null()); c
    }
    fn list(input: &str, n: &str, free: bool) -> Result<Vec<Video>, String> {
        let out = tool().args(["--simulate", "--flat-playlist", "--playlist-end", n, "-J", "--", input]).output().map_err(|_| MISSING.to_owned())?;
        if !out.status.success() { return Err(if online() { "YouTube no respondió. Inténtalo de nuevo en un momento." } else { OFFLINE }.into()); }
        let page: Page = serde_json::from_slice(&out.stdout).map_err(|_| "YouTube devolvió resultados que no se pueden leer.".to_owned())?;
        Ok(page.entries.into_iter().flatten().filter(|v| valid_id(&v.id)).map(|v| v.video(free)).collect())
    }
    /// Busca a la vez las canciones originales y las de licencia libre; el panel enseña unas u otras.
    /// Cualquiera de las dos se puede cargar: las originales también se bajan con yt-dlp.
    pub fn search_with_ytdlp(query: &str, _: &str) -> Result<Vec<Video>, String> {
        let page = |sp: &str| { let mut url = Url::parse("https://www.youtube.com/results").expect("URL fija"); url.query_pairs_mut().append_pair("search_query", query).append_pair("sp", sp); url.to_string() };
        // YouTube Music dice cuáles son las canciones, aunque sin artista ni duración: de ahí solo se usa el identificador.
        let mut music = Url::parse("https://music.youtube.com/search").expect("URL fija"); music.query_pairs_mut().append_pair("q", query); music.set_fragment(Some("songs"));
        // «Provided to YouTube» es lo que escriben las discográficas. Los dos filtros son Creative Commons de 4 a 20 minutos y de menos de 4.
        let from = [(format!("ytsearch20:{query} \"Provided to YouTube\""), false), (format!("ytsearch15:{query} official audio"), false), (format!("ytsearch15:{query}"), false), (music.to_string(), false), (page("EgQYAzAB"), true), (page("EgQYATAB"), true)];
        let mut got: Vec<Result<Vec<Video>, String>> = std::thread::scope(|s| { let jobs: Vec<_> = from.iter().map(|(term, free)| s.spawn(move || list(term, "20", *free))).collect(); jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("La búsqueda falló.".into()))).collect() });
        if got.iter().all(|r| r.is_err()) { return got.swap_remove(0); }
        let mut got = got.into_iter().map(|r| r.unwrap_or_default()); let mut next = || got.next().unwrap_or_default(); let label = next(); let mut wide = next(); wide.extend(next()); let songs: Vec<String> = next().into_iter().map(|v| v.id).collect(); let mut free = next(); free.extend(next());
        Ok(super::sort_songs(query, label, wide, &songs, free))
    }
    /// Datos de un enlace. Si YouTube no contesta, al menos se puede enlazar un archivo.
    pub fn look_up(id: &str) -> Video {
        tool().args(["--simulate", "--no-playlist", "--ignore-no-formats-error", "-J", "--"]).arg(format!("https://www.youtube.com/watch?v={id}")).output().ok().and_then(|o| serde_json::from_slice::<Item>(&o.stdout).ok()).filter(|v| v.id == id).map(|v| v.video(false))
            .unwrap_or_else(|| Video { id: id.into(), title: "Vídeo de YouTube".into(), ..Default::default() })
    }

    pub struct Job { pub video: Video, pub to: To, part: Arc<AtomicU32>, stop: Arc<AtomicBool>, done: mpsc::Receiver<Result<PathBuf, String>> }
    impl Job { pub fn part(&self) -> f32 { (self.part.load(Relaxed) as f32 / 1000.0).min(1.0) } }
    #[derive(Deserialize)]
    struct Got { filepath: PathBuf, title: Option<String>, channel: Option<String>, license: Option<String> }

    fn download(v: &Video, dir: &Path, mp4: bool, part: &AtomicU32, stop: &AtomicBool) -> Result<PathBuf, String> {
        if v.dur > LONGEST { return Err("dura más de media hora".into()); } fs::create_dir_all(dir).map_err(|e| e.to_string())?; let url = format!("https://www.youtube.com/watch?v={}", v.id);
        // Se baja cualquier canción; solo se limita la duración y se descartan los directos.
        // Sin ffmpeg no se puede convertir ni unir: se toma lo que YouTube ya da en un solo archivo.
        let ffmpeg = crate::film::works(&crate::film::ffmpeg()); let kind: &[&str] = match (mp4, ffmpeg) { (false, true) => &["-f", "bestaudio/best", "-x", "--audio-format", "mp3", "--audio-quality", "0"], (false, false) => &["-f", "bestaudio[ext=m4a]/best[ext=mp4]"], (true, true) => &["-f", "bv*[vcodec^=avc1][height<=1080]+ba[ext=m4a]/b[ext=mp4]", "--merge-output-format", "mp4"], (true, false) => &["-f", "b[ext=mp4]"] };
        let mut child = tool().args(["--no-playlist", "--newline", "--progress", "--progress-template", "download:PARTE %(progress._percent_str)s", "--match-filters", &format!("duration<=?{LONGEST} & !is_live"), "--no-mtime", "-o", "%(title).120B [%(id)s].%(ext)s", "--print", "after_move:%(.{filepath,title,channel,license})j", "-P"]).arg(dir).args(kind).args(Some(crate::film::ffmpeg()).filter(|p| p.is_absolute()).map(|p| format!("--ffmpeg-location={}", p.display()))).arg("--").arg(&url).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| MISSING.to_owned())?;
        let (tx, rx) = mpsc::channel::<String>(); let pipes: [Box<dyn Read + Send>; 2] = [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
        for p in pipes { let tx = tx.clone(); std::thread::spawn(move || { for l in BufReader::new(p).split(b'\n').map_while(Result::ok) { let _ = tx.send(String::from_utf8_lossy(&l).trim().to_owned()); } }); } drop(tx);
        let (mut got, mut bad) = (None, None);
        loop {
            if stop.load(Relaxed) { let _ = child.kill(); let _ = child.wait(); clean(dir, &v.id); return Err(String::new()); }
            match rx.recv_timeout(Duration::from_millis(150)) {
                Ok(l) => if let Some(p) = l.strip_prefix("PARTE ") { if let Ok(p) = p.trim().trim_end_matches('%').parse::<f32>() { part.store((p * 10.0) as u32, Relaxed); } } else if l.starts_with('{') { got = serde_json::from_str::<Got>(&l).ok(); } else if l.starts_with("ERROR") { bad = Some(l); },
                Err(mpsc::RecvTimeoutError::Timeout) => {} Err(_) => break,
            }
        }
        let ok = child.wait().is_ok_and(|s| s.success()); if let Some(b) = bad { eprintln!("yt-dlp: {b}"); }
        match got { Some(g) if ok && g.filepath.is_file() => { credit(dir, &g, &url); Ok(g.filepath) } _ if ok => Err("no se pudo bajar. Prueba otra vez o actualiza yt-dlp".into()), _ => Err("no se pudo bajar. Prueba otra vez o actualiza yt-dlp".into()) }
    }
    /// Quita los trozos de una descarga cancelada.
    fn clean(dir: &Path, id: &str) { for e in fs::read_dir(dir).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if n.contains(&format!("[{id}]")) && (n.ends_with(".part") || n.ends_with(".ytdl")) { let _ = fs::remove_file(e.path()); } } }
    /// La licencia pide citar al autor: queda apuntado junto a los archivos.
    fn credit(dir: &Path, g: &Got, url: &str) { use std::io::Write; let f = |s: &Option<String>| s.clone().unwrap_or_default(); if let Ok(mut o) = fs::OpenOptions::new().create(true).append(true).open(dir.join("creditos.txt")) { let _ = writeln!(o, "{} | {} | {} | {url}", f(&g.title), f(&g.channel), f(&g.license)); } }

    impl Youtube {
        pub fn fetch(&mut self, video: Video, dir: PathBuf, mp4: bool, to: To) {
            if let Some(j) = self.jobs.get_mut(&video.id) { j.to = to; return; } let (part, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false))); let (tx, done) = mpsc::channel(); let (p, s, v) = (part.clone(), stop.clone(), video.clone());
            std::thread::spawn(move || { let _ = tx.send(download(&v, &dir, mp4, &p, &s)); }); self.jobs.insert(video.id.clone(), Job { video, to, part, stop, done });
        }
        pub fn cancel(&self, id: &str) { if let Some(j) = self.jobs.get(id) { j.stop.store(true, Relaxed); } }
        pub fn finished(&mut self) -> Vec<(Job, Result<PathBuf, String>)> {
            let l: Vec<_> = self.jobs.iter().filter_map(|(id, j)| match j.done.try_recv() { Ok(r) => Some((id.clone(), r)), Err(mpsc::TryRecvError::Disconnected) => Some((id.clone(), Err("la descarga se interrumpió".into()))), _ => None }).collect(); l.into_iter().filter_map(|(id, r)| self.jobs.remove(&id).map(|j| (j, r))).collect()
        }
    }
}

/// Minúsculas sin acentos ni signos.
#[cfg(not(target_os = "android"))]
fn words(s: &str) -> Vec<String> {
    let s: String = s.to_lowercase().chars().map(|c| match c { 'á' | 'à' | 'ä' | 'â' => 'a', 'é' | 'è' | 'ë' | 'ê' => 'e', 'í' | 'ì' | 'ï' | 'î' => 'i', 'ó' | 'ò' | 'ö' | 'ô' => 'o', 'ú' | 'ù' | 'ü' | 'û' => 'u', 'ñ' => 'n', c => c }).collect();
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}
/// Originales primero, de la más segura a la menos, y después las libres. `label`: lo que dan las discográficas; `songs`: lo que YouTube Music llama canción.
#[cfg(not(target_os = "android"))]
fn sort_songs(query: &str, label: Vec<Video>, wide: Vec<Video>, songs: &[String], free: Vec<Video>) -> Vec<Video> {
    const ALTERED: [&str; 28] = ["cover", "covers", "karaoke", "instrumental", "remix", "remixed", "mashup", "nightcore", "slowed", "sped", "8d", "live", "vivo", "tribute", "tributo", "lyrics", "lyric", "letra", "sub", "subtitulado", "traducida", "tutorial", "acapella", "acoustic", "acustico", "reverb", "bootleg", "edit"];
    let asked = words(query); let labels = label.len(); let mut all: Vec<(i32, Video)> = vec![];
    for (i, mut v) in label.into_iter().chain(wide).enumerate() {
        if !is_song(&v) || all.iter().any(|(_, o)| o.id == v.id) { continue; }
        let title = words(&v.title); if title.iter().any(|w| ALTERED.contains(&w.as_str()) && !asked.contains(w)) { continue; }
        let mut by = words(&v.channel).concat(); for tail in ["topic", "vevo", "oficial", "official"] { if let Some(b) = by.strip_suffix(tail) { by = b.into(); } }
        let known = songs.contains(&v.id); let artist = by.len() > 2 && (asked.concat().contains(&by) || title.concat().contains(&by));
        if !(known || artist) { continue; } let whole = asked.iter().all(|w| title.contains(w) || by.contains(w.as_str()));
        v.orig = true; all.push((known as i32 * 3 + artist as i32 * 4 + whole as i32 * 4 + (i < labels) as i32 * 2, v));
    }
    all.sort_by_key(|(n, _)| std::cmp::Reverse(*n)); let mut rows: Vec<Video> = all.into_iter().map(|(_, v)| v).collect();
    for v in free { if !is_song(&v) { continue; } if let Some(o) = rows.iter_mut().find(|o| o.id == v.id) { o.free = true; } else { rows.push(v); } }
    rows
}

/// ¿Es una canción suelta? Fuera sesiones largas, clips, conciertos, entrevistas, reacciones y noticias.
pub fn is_song(v: &Video) -> bool {
    const WORDS: [&str; 47] = ["concert", "concierto", "tour", "reaction", "reacts", "reacción", "reacciona", "interview", "entrevista", "documentary", "documental", "tutorial", "review", "news", "noticias", "trailer", "teaser", "vlog", "vlogs", "episode", "episodio", "podcast", "parody", "parodia", "reversed", "reversings", "diary", "ytph", "unboxing", "gameplay", "explained", "meets", "millonaria", "biografía", "biography", "bathroom", "nonstop", "hiding", "arrest", "truth", "mansion", "married", "couple", "tracklist", "compilation", "recopilación", "infiltre"];
    const PARTS: [&str; 29] = ["mix 20", "mixtape", "music for ", "música para ", "best of ", "(live", "[live", " - live", "live at ", "live from ", "live performance", "live show", "live en ", "en vivo", "full album", "álbum completo", "how to ", "non stop", "non-stop", "type beat", "behind the", "making of", "por qué", "continuous mix", "for travel", "ao vivo", "final del show", "top 10", "real reason"];
    let t = v.title.to_lowercase(); (60..=600).contains(&v.dur) && !t.contains(['?', '¿']) && !t.ends_with(" live") && !PARTS.iter().any(|p| t.contains(p)) && !t.split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.contains(&w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deja_canciones_y_quita_videos() {
        let song = |t: &str, dur| is_song(&Video { title: t.into(), dur, ..Default::default() });
        for (t, d) in [("Baby", 215), ("Justin Bieber - Changes ( Music Audio 2020)", 270), ("Aventura, Bad Bunny - Volví (Letra/Lyrics)", 232), ("Tyree - House Music Is My Life (Hip House Remix)", 354), ("LA CUMBIA POTOSINA ((LIMPIA)) 2025 GRUPO JUJUY", 289), ("Live Your Life", 338), ("Bad Bunny - Caile (Instrumental)", 273)] { assert!(song(t, d), "{t}"); }
        for (t, d) in [("Justin & Hailey Bieber | House Tour UPDATED", 556), ("Was Justin Bieber Really a Victim of Diddy? The Shocking Truth", 608), ("Justin Bieber Live at Jingle Ball | Atlanta", 245), ("Me infiltre al Concierto de BAD BUNNY", 930), ("Justin Bieber- Baby (COVER)", 21), ("Deep House Mix 2025", 3600), ("Best Deep House Mix 2026 Night Drive Music", 506), ("The BEST Deep House Music For UNWINDING By The Ocean", 280), ("¿Cómo Bad Bunny conquistó el mundo?", 288), ("Bad Bunny Callaíta (Live) Mexico City", 300), ("True Jackson Meets Justin Bieber!", 426)] { assert!(!song(t, d), "{t}"); }
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn pone_delante_las_originales() {
        let v = |id: &str, t: &str, c: &str| Video { id: id.into(), title: t.into(), channel: c.into(), dur: 200, ..Default::default() };
        let rows = sort_songs("bad bunny titi me pregunto", vec![v("otra", "Me Porto Bonito", "Bad Bunny"), v("copia", "Titi Me Pregunto", "Release - Topic"), v("buena", "Tití Me Preguntó", "Bad Bunny")],
            vec![v("remix", "Bad Bunny - Tití Me Preguntó (Remix)", "Bad Bunny"), v("letra", "Bad Bunny - Tití Me Preguntó (Letra)", "Letras"), v("buena", "Tití Me Preguntó", "Bad Bunny")], &["buena".into(), "copia".into()], vec![Video { free: true, ..v("libre", "Titi me pregunto cover", "Alguien") }]);
        assert_eq!(rows[0].id, "buena"); assert!(rows.iter().all(|v| v.id != "remix" && v.id != "letra")); let l = rows.last().unwrap(); assert!(l.id == "libre" && l.free && !l.orig);
        assert_eq!(sort_songs("gasolina remix", vec![], vec![v("r", "Gasolina (Remix)", "Daddy Yankee")], &["r".into()], vec![]).len(), 1);
    }

    #[test]
    fn accepts_links_and_rejects_impostors() {
        let id = "xA_bcdE012-";
        for url in [
            format!("https://www.youtube.com/watch?v={id}&list=hi"),
            format!("Pista compartida https://youtu.be/{id}?si=123"),
            format!("https://m.youtube.com/shorts/{id}/"),
        ] {
            assert_eq!(video_id(&url).as_deref(), Some(id));
        }
        for url in [
            format!("https://youtube.com.invalid/watch?v={id}"),
            format!("https://youtube.com@invalid.test/watch?v={id}"),
            format!("https://youtube.com/playlist?v={id}"),
            "https://youtu.be/bad".into(),
        ] {
            assert_eq!(video_id(&url), None);
        }
    }

    #[test]
    fn parses_metadata_and_retains_links() {
        let rows = parse_rows(r#"[{"id":"xA_bcdE012-","title":"Pista","channel":"Canal","dur":200},{"id":"mal","title":"","channel":"","dur":1}]"#).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(parse_fetched(r#"{"path":"/a/b.m4a","title":"T","artist":"C"}"#).unwrap().path, Path::new("/a/b.m4a"));
        assert_eq!(rows[0].channel, "Canal");
        let root = std::env::temp_dir().join(format!("hz404-youtube-{}-{}", std::process::id(), crate::library::now()));
        let path = root.join("mi-pista.mp3");
        let mut youtube = Youtube::new(&root);
        youtube.link(&root, &rows[0].id, path.clone()).unwrap();
        assert_eq!(Youtube::new(&root).local(&rows[0].id), Some(path.as_path()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn repeated_title_search_uses_the_cache() {
        let mut youtube = Youtube::new(Path::new(""));
        let query = "Pista de prueba".to_owned();
        let id = "xA_bcdE012-".to_owned();
        let (tx, rx) = mpsc::channel();
        youtube.begin_search(query.clone(), move |_, _| Ok(vec![Video {
            id, title: "Pista".into(), channel: "Canal".into(), ..Default::default()
        }]), move || { let _ = tx.send(()); });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        youtube.poll();
        assert!(!youtube.busy);
        youtube.begin_search(query, |_, _| unreachable!("la búsqueda ya está en caché"), || {});
        assert!(!youtube.busy);
        assert_eq!(youtube.rows[0].title, "Pista");
    }
}
