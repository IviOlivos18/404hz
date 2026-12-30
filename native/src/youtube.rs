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
}

pub struct Link {
    pub video: Video,
    pub deck: usize,
    pub ticket: u64,
}

/// Cuántos resultados se piden en cada tanda.
pub const PAGE: usize = 50;

struct Answer {
    serial: u64,
    query: String,
    start: usize,
    result: Result<Vec<Video>, String>,
}

pub struct Youtube {
    pub query: String,
    pub key: String,
    pub rows: Vec<Video>,
    pub pending: Option<Link>,
    pub note: String,
    pub busy: bool,
    /// YouTube puede dar más resultados debajo de los que ya se ven.
    pub more: bool,
    pub more_busy: bool,
    /// Último fallo al pedir más resultados; vacío si todo bien.
    pub more_note: String,
    #[cfg(not(target_os = "android"))]
    pub jobs: HashMap<String, Job>,
    /// Fichas pedidas por adelantado.
    #[cfg(not(target_os = "android"))]
    ahead: HashMap<String, desktop::Ahead>,
    links: HashMap<String, PathBuf>,
    cache: VecDeque<(String, Instant, Vec<Video>)>,
    serial: u64,
    asked: String,
    offset: usize,
    results: (mpsc::Sender<Answer>, mpsc::Receiver<Answer>),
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
            more: false,
            more_busy: false,
            more_note: String::new(),
            #[cfg(not(target_os = "android"))]
            jobs: HashMap::new(),
            #[cfg(not(target_os = "android"))]
            ahead: HashMap::new(),
            links,
            cache: VecDeque::new(),
            serial: 0,
            asked: String::new(),
            offset: 0,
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
        self.more = false;
        self.more_busy = false;
        self.more_note.clear();
        self.asked.clear();
        self.offset = 0;
        self.rows = vec![Video {
            title: local_title.unwrap_or_else(|| "Vídeo de YouTube".into()),
            id: id.clone(),
            channel: id,
            ..Default::default()
        }];
        self.note = String::new();
    }

    pub fn begin_search(&mut self, query: String, search: impl FnOnce(&str, &str, usize) -> Result<Vec<Video>, String> + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        self.serial += 1;
        self.more_busy = false;
        self.more_note.clear();
        self.asked = query.clone();
        self.cache.retain(|(_, time, _)| time.elapsed() < Duration::from_secs(300));
        if let Some((_, _, cached)) = self.cache.iter().find(|(q, _, _)| q == &query) {
            self.rows = cached.clone();
            self.offset = self.rows.len();
            self.more = self.rows.len() >= PAGE;
            self.busy = false;
            self.note = result_note(&self.rows).into();
            return;
        }

        self.rows.clear();
        self.offset = 0;
        self.more = false;
        self.busy = true;
        self.note = "Buscando…".into();
        let serial = self.serial;
        let tx = self.results.0.clone();
        let key = self.key.trim().to_owned();
        std::thread::spawn(move || {
            let result = search(&query, &key, 0);
            let _ = tx.send(Answer { serial, query, start: 0, result });
            wake();
        });
    }

    /// Pide la siguiente tanda de resultados sin borrar los que ya se ven.
    pub fn load_more(&mut self, search: impl FnOnce(&str, &str, usize) -> Result<Vec<Video>, String> + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        if self.busy || self.more_busy || !self.more || self.rows.is_empty() {
            return;
        }
        let query = self.asked.clone();
        let key = self.key.trim().to_owned();
        let start = self.offset.max(self.rows.len());
        self.more_busy = true;
        self.more_note.clear();
        let serial = self.serial;
        let tx = self.results.0.clone();
        std::thread::spawn(move || {
            let result = search(&query, &key, start);
            let _ = tx.send(Answer { serial, query, start, result });
            wake();
        });
    }

    pub fn poll(&mut self) {
        while let Ok(answer) = self.results.1.try_recv() {
            if answer.serial != self.serial {
                continue;
            }
            if answer.start == 0 {
                self.busy = false;
                self.more_busy = false;
                match answer.result {
                    Ok(rows) => {
                        self.offset = rows.len();
                        self.more = rows.len() >= PAGE;
                        self.more_note.clear();
                        self.note = result_note(&rows).into();
                        self.cache.push_back((answer.query, Instant::now(), rows.clone()));
                        if self.cache.len() > 20 {
                            self.cache.pop_front();
                        }
                        self.rows = rows;
                    }
                    Err(error) => {
                        self.more = false;
                        self.offset = 0;
                        self.note = error;
                    }
                }
            } else {
                self.more_busy = false;
                match answer.result {
                    Ok(rows) => {
                        let got = rows.len();
                        self.offset = answer.start + got;
                        self.more = got >= PAGE;
                        self.more_note.clear();
                        for v in rows {
                            if !self.rows.iter().any(|o| o.id == v.id) {
                                self.rows.push(v);
                            }
                        }
                        if let Some((_, _, cached)) = self.cache.iter_mut().rev().find(|(q, _, _)| q == &answer.query) {
                            *cached = self.rows.clone();
                        }
                    }
                    Err(error) => self.more_note = error,
                }
            }
        }
    }
}

fn result_note(rows: &[Video]) -> &'static str {
    if rows.is_empty() { "Sin resultados." }
    else if cfg!(target_os = "android") { if rows.len() >= PAGE { "Toca A o B para cargar la canción. Baja para ver más." } else { "Toca A o B para cargar la canción en ese plato." } }
    else if rows.len() >= PAGE { "Arrastra una canción a un plato. Baja para ver más." }
    else { "Arrastra una canción a un plato." }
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
        .map(|r| Video { id: r.id, title: r.title, channel: r.channel, dur: r.dur }).collect())
}

#[cfg(not(target_os = "android"))]
pub use desktop::{look_up, online, search_with_ytdlp, Job};
#[cfg(not(target_os = "android"))]
mod desktop {
    //! Búsqueda y descarga con yt-dlp.
    use super::*;
    use crate::app::To;
    use std::{io::{BufRead, BufReader, Read}, process::{Command, Stdio}, sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}}};
    const MISSING: &str = "Falta yt-dlp. Instálalo para usar YouTube.";

    #[derive(Deserialize)]
    struct Item { id: String, title: Option<String>, channel: Option<String>, uploader: Option<String>, duration: Option<f64> }
    impl Item { fn video(self) -> Video { Video { title: self.title.map(|t| readable(&t)).filter(|t| !t.is_empty()).unwrap_or_else(|| self.id.clone()), id: self.id, channel: self.channel.or(self.uploader).map(|c| readable(&c)).unwrap_or_default(), dur: self.duration.unwrap_or(0.0) as u32 } } }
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
    fn list(input: &str, start: usize, count: usize) -> Result<Vec<Video>, String> {
        let mut c = tool();
        c.args(["--simulate", "--flat-playlist", "--playlist-end", &(start + count).to_string()]);
        if start > 0 { c.args(["--playlist-start", &(start + 1).to_string()]); }
        let out = c.args(["-J", "--", input]).output().map_err(|_| MISSING.to_owned())?;
        if !out.status.success() { return Err(if online() { "YouTube no respondió. Inténtalo de nuevo en un momento." } else { OFFLINE }.into()); }
        let page: Page = serde_json::from_slice(&out.stdout).map_err(|_| "YouTube devolvió resultados que no se pueden leer.".to_owned())?;
        Ok(page.entries.into_iter().flatten().filter(|v| valid_id(&v.id)).map(|v| v.video()).collect())
    }
    /// Busca en YouTube tal cual: mismos resultados, en el mismo orden y por tandas.
    pub fn search_with_ytdlp(query: &str, _: &str, start: usize) -> Result<Vec<Video>, String> {
        list(&format!("ytsearchall:{query}"), start, PAGE)
    }
    /// Datos de un enlace. Si YouTube no contesta, al menos se puede enlazar un archivo.
    pub fn look_up(id: &str) -> Video {
        tool().args(["--simulate", "--no-playlist", "--ignore-no-formats-error", "-J", "--"]).arg(format!("https://www.youtube.com/watch?v={id}")).output().ok().and_then(|o| serde_json::from_slice::<Item>(&o.stdout).ok()).filter(|v| v.id == id).map(|v| v.video())
            .unwrap_or_else(|| Video { id: id.into(), title: "Vídeo de YouTube".into(), ..Default::default() })
    }

    pub struct Job { pub video: Video, pub to: To, part: Arc<AtomicU32>, stop: Arc<AtomicBool>, done: mpsc::Receiver<Result<PathBuf, String>>, /// Lo que ya se puede ir tocando mientras baja.
        live: Live, pub started: bool }
    /// Archivo que va creciendo, el definitivo, y si ya está completo.
    type Live = Arc<std::sync::Mutex<Option<(PathBuf, PathBuf, Arc<AtomicBool>)>>>;
    impl Job { pub fn part(&self) -> f32 { (self.part.load(Relaxed) as f32 / 1000.0).min(1.0) }
        /// Lo bajado hasta ahora, cuando ya hay para empezar.
        pub fn ready(&self) -> Option<(PathBuf, PathBuf, Arc<AtomicBool>)> { self.live.lock().unwrap().clone() } }
    #[derive(Deserialize)]
    struct Got { filepath: PathBuf, title: Option<String>, channel: Option<String>, license: Option<String> }

    /// Ficha de un vídeo pedida antes de cargarlo: `None` mientras llega; dentro, el archivo si salió bien.
    #[derive(Clone)]
    pub struct Ahead { at: Instant, file: Arc<std::sync::Mutex<Option<Option<PathBuf>>>> }
    impl Ahead {
        /// YouTube tarda unos segundos en dar permiso para bajar. Pidiéndolo al señalar la canción, esa espera ya ha pasado al cargarla.
        fn ask(id: &str) -> Self {
            let a = Self { at: Instant::now(), file: Default::default() }; let (out, id) = (a.file.clone(), id.to_owned());
            std::thread::spawn(move || {
                let r = tool().args(["--simulate", "--no-playlist", "-f", "bestaudio/best", "-J", "--"]).arg(format!("https://www.youtube.com/watch?v={id}")).stderr(Stdio::null()).output().ok().filter(|o| o.status.success() && o.stdout.starts_with(b"{"));
                let p = r.and_then(|o| { let d = notes(); fs::create_dir_all(&d).ok()?; let p = d.join(format!("{id}.json")); fs::write(&p, o.stdout).ok()?; Some(p) }); *out.lock().unwrap() = Some(p);
            }); a
        }
        /// Espera a que llegue, si está en camino.
        fn wait(&self, stop: &AtomicBool) -> Option<PathBuf> { loop { if let Some(p) = &*self.file.lock().unwrap() { return p.clone(); } if stop.load(Relaxed) || self.at.elapsed() > Duration::from_secs(30) { return None; } std::thread::sleep(Duration::from_millis(30)); } }
    }
    /// Las fichas solo valen para esta sesión.
    fn notes() -> PathBuf { std::env::temp_dir().join(format!("hz404-yt-{}", std::process::id())) }
    impl Drop for Youtube { fn drop(&mut self) { if !self.ahead.is_empty() { let _ = fs::remove_dir_all(notes()); } } }
    /// De dónde se baja: la ficha ya pedida o el enlace.
    fn from(c: &mut Command, info: Option<&Path>, url: &str) { match info { Some(p) => c.arg("--load-info-json").arg(p), None => c.arg("--").arg(url) }; }

    fn download(v: &Video, dir: &Path, mp4: bool, part: &AtomicU32, stop: &AtomicBool) -> Result<PathBuf, String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?; let url = format!("https://www.youtube.com/watch?v={}", v.id);
        // Se baja cualquier canción o mezcla, dure lo que dure; solo se descartan los directos. En las largas la imagen baja a 720, que es a lo que se enseña.
        // Sin ffmpeg no se puede convertir ni unir: se toma lo que YouTube ya da en un solo archivo.
        let ffmpeg = crate::film::works(&crate::film::ffmpeg()); let kind: &[&str] = match (mp4, ffmpeg) { (false, true) => &["-f", "bestaudio/best", "-x", "--audio-format", "mp3", "--audio-quality", "0"], (false, false) => &["-f", "bestaudio[ext=m4a]/best[ext=mp4]"], (true, true) if v.dur > 1800 => &["-f", "bv*[vcodec^=avc1][height<=720]+ba[ext=m4a]/b[ext=mp4]", "--merge-output-format", "mp4"], (true, true) => &["-f", "bv*[vcodec^=avc1][height<=1080]+ba[ext=m4a]/b[ext=mp4]", "--merge-output-format", "mp4"], (true, false) => &["-f", "b[ext=mp4]"] };
        let mut child = tool().args(["--no-playlist", "--newline", "--progress", "--progress-template", "download:PARTE %(progress._percent_str)s", "--match-filters", "!is_live", "--no-mtime", "-o", "%(title).120B [%(id)s].%(ext)s", "--print", "after_move:%(.{filepath,title,channel,license})j", "-P"]).arg(dir).args(kind).args(Some(crate::film::ffmpeg()).filter(|p| p.is_absolute()).map(|p| format!("--ffmpeg-location={}", p.display()))).arg("--").arg(&url).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| MISSING.to_owned())?;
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
    /// Nombre de archivo que vale en los tres sistemas.
    fn safe(s: &str) -> String { let s: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(100).collect(); let s = s.trim().trim_start_matches('.').trim(); if s.is_empty() { "Canción".into() } else { s.into() } }
    /// Baja el sonido y lo convierte a MP3 sobre la marcha, para tocarlo sin esperar al final. `None`: no se pudo empezar y hay que bajarla como siempre.
    fn play_while(v: &Video, dir: &Path, part: &AtomicU32, stop: &AtomicBool, live: &Live, info: Option<&Path>) -> Option<Result<PathBuf, String>> {
        const ENOUGH: u64 = 100_000; if !crate::film::works(&crate::film::ffmpeg()) { return None; } fs::create_dir_all(dir).ok()?; let url = format!("https://www.youtube.com/watch?v={}", v.id);
        let last = dir.join(format!("{} [{}].mp3", safe(&v.title), v.id)); let tmp = dir.join(format!("bajando [{}].mp3.part", v.id)); let _ = fs::remove_file(&tmp);
        let mut get = tool(); get.args(["--no-playlist", "--newline", "--progress", "--progress-template", "download:PARTE %(progress._percent_str)s", "--match-filters", "!is_live", "-f", "bestaudio/best", "-o", "-"]); from(&mut get, info, &url);
        let mut get = get.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
        let sound = get.stdout.take().unwrap(); let notes = get.stderr.take().unwrap(); let mut ff = Command::new(crate::film::ffmpeg()); #[cfg(windows)] std::os::windows::process::CommandExt::creation_flags(&mut ff, 0x0800_0000);
        let Ok(mut mp3) = ff.args(["-v", "error", "-y", "-i", "pipe:0", "-vn", "-c:a", "libmp3lame"]).args(if v.dur > 3600 { ["-b:a", "192k"] } else { ["-q:a", "0"] }).args(["-flush_packets", "1", "-f", "mp3"]).arg(&tmp).stdin(Stdio::from(sound)).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { let _ = get.kill(); let _ = get.wait(); return None };
        let (tx, rx) = mpsc::channel::<String>(); std::thread::spawn(move || { for l in BufReader::new(notes).split(b'\n').map_while(Result::ok) { let _ = tx.send(String::from_utf8_lossy(&l).trim().to_owned()); } });
        let done = Arc::new(AtomicBool::new(false)); let mut given = false; let mut code = None;
        while code.is_none() {
            // Al cancelar, lo que ya sonaba se queda con lo que llegó a bajar.
            if stop.load(Relaxed) { let _ = get.kill(); let _ = mp3.kill(); let _ = get.wait(); let _ = mp3.wait(); done.store(true, std::sync::atomic::Ordering::Release); let _ = fs::remove_file(&tmp); return Some(Err(String::new())); }
            while let Ok(l) = rx.try_recv() { if let Some(p) = l.strip_prefix("PARTE ") { if let Ok(p) = p.trim().trim_end_matches('%').parse::<f32>() { part.store((p * 10.0) as u32, Relaxed); } } else if l.starts_with("ERROR") { eprintln!("yt-dlp: {l}"); } }
            if !given && fs::metadata(&tmp).is_ok_and(|m| m.len() >= ENOUGH) { given = true; *live.lock().unwrap() = Some((tmp.clone(), last.clone(), done.clone())); }
            code = mp3.try_wait().ok().flatten(); if code.is_none() { std::thread::sleep(Duration::from_millis(80)); }
        }
        let ok = get.wait().is_ok_and(|s| s.success()) && code.is_some_and(|c| c.success()) && fs::metadata(&tmp).is_ok_and(|m| m.len() > 1000); done.store(true, std::sync::atomic::Ordering::Release);
        if ok && fs::rename(&tmp, &last).is_ok() { credit(dir, &Got { filepath: last.clone(), title: Some(v.title.clone()), channel: Some(v.channel.clone()), license: None }, &url); return Some(Ok(last)); }
        let _ = fs::remove_file(&tmp); if given { Some(Err("la descarga se cortó. Prueba otra vez".into())) } else { None }
    }
    /// HZ404_YTDLP tiene que ser un yt-dlp de mentira que dé un sonido de más de media hora.
    #[cfg(test)]
    #[test] fn baja_mezclas_de_horas() {
        if std::env::var_os("HZ404_FALSO").is_none() { return; } let dir = std::env::temp_dir().join(format!("hz404-larga-{}", std::process::id())); let v = Video { id: "xA_bcdE012-".into(), title: "Mezcla".into(), dur: 7200, ..Default::default() }; let live = Live::default();
        let r = play_while(&v, &dir, &AtomicU32::new(0), &AtomicBool::new(false), &live, None).unwrap(); assert!(live.lock().unwrap().is_some()); assert!(r.unwrap().is_file()); fs::remove_dir_all(dir).unwrap();
    }
    /// Quita los trozos de una descarga cancelada.
    fn clean(dir: &Path, id: &str) { for e in fs::read_dir(dir).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if n.contains(&format!("[{id}]")) && (n.ends_with(".part") || n.ends_with(".ytdl")) { let _ = fs::remove_file(e.path()); } } }
    /// La licencia pide citar al autor: queda apuntado junto a los archivos.
    fn credit(dir: &Path, g: &Got, url: &str) { use std::io::Write; let f = |s: &Option<String>| s.clone().unwrap_or_default(); if let Ok(mut o) = fs::OpenOptions::new().create(true).append(true).open(dir.join("creditos.txt")) { let _ = writeln!(o, "{} | {} | {} | {url}", f(&g.title), f(&g.channel), f(&g.license)); } }

    impl Youtube {
        pub fn fetch(&mut self, video: Video, dir: PathBuf, mp4: bool, to: To) {
            if let Some(j) = self.jobs.get_mut(&video.id) { j.to = to; return; } let (part, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false))); let (tx, done) = mpsc::channel(); let (p, s, v) = (part.clone(), stop.clone(), video.clone()); let live = Live::default(); let (l, now) = (live.clone(), matches!(to, To::Deck(..)) && !mp4);
            let ahead = self.ahead.get(&v.id).filter(|a| a.at.elapsed() < Duration::from_secs(3600)).cloned();
            std::thread::spawn(move || { let r = if now { let info: Option<PathBuf> = ahead.and_then(|a| a.wait(&s)); info.and_then(|i| play_while(&v, &dir, &p, &s, &l, Some(&i))).or_else(|| play_while(&v, &dir, &p, &s, &l, None)) } else { None }; let _ = tx.send(r.unwrap_or_else(|| download(&v, &dir, mp4, &p, &s))); }); self.jobs.insert(video.id.clone(), Job { video, to, part, stop, done, live, started: false });
        }
        /// Prepara la canción que se está señalando. Tres a la vez como mucho, para no molestar a YouTube.
        pub fn prepare(&mut self, id: &str) {
            if self.jobs.contains_key(id) || self.ahead.get(id).is_some_and(|a| a.at.elapsed() < Duration::from_secs(3600)) || self.ahead.values().filter(|a| a.file.lock().unwrap().is_none()).count() >= 3 { return; }
            self.ahead.insert(id.into(), Ahead::ask(id));
        }
        pub fn cancel(&self, id: &str) { if let Some(j) = self.jobs.get(id) { j.stop.store(true, Relaxed); } }
        pub fn finished(&mut self) -> Vec<(Job, Result<PathBuf, String>)> {
            let l: Vec<_> = self.jobs.iter().filter_map(|(id, j)| match j.done.try_recv() { Ok(r) => Some((id.clone(), r)), Err(mpsc::TryRecvError::Disconnected) => Some((id.clone(), Err("la descarga se interrumpió".into()))), _ => None }).collect(); l.into_iter().filter_map(|(id, r)| self.jobs.remove(&id).map(|j| (j, r))).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muestra_los_resultados_de_youtube_tal_cual() {
        let rows = parse_rows(r#"[{"id":"xA_bcdE012-","title":"Corta","channel":"Canal","dur":21},{"id":"yyB_cdeF345","title":"Larga (Live)","channel":"Otro","dur":1500}]"#).unwrap();
        assert_eq!(rows.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["xA_bcdE012-", "yyB_cdeF345"]);
        assert_eq!(rows[1].title, "Larga (Live)");
        assert_eq!(rows[1].dur, 1500);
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
        youtube.begin_search(query.clone(), move |_, _, _| Ok(vec![Video {
            id, title: "Pista".into(), channel: "Canal".into(), ..Default::default()
        }]), move || { let _ = tx.send(()); });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        youtube.poll();
        assert!(!youtube.busy);
        youtube.begin_search(query, |_, _, _| unreachable!("la búsqueda ya está en caché"), || {});
        assert!(!youtube.busy);
        assert_eq!(youtube.rows[0].title, "Pista");
    }

    #[test]
    fn carga_mas_resultados_sin_repetir() {
        let list = |from: usize, to: usize| -> Vec<Video> {
            (from..to).map(|i| Video { id: format!("v{i}"), title: format!("Pista {i}"), ..Default::default() }).collect()
        };
        let mut youtube = Youtube::new(Path::new(""));
        let (tx, rx) = mpsc::channel();
        youtube.begin_search("q".into(), {
            let first = list(0, PAGE);
            move |_, _, start| { assert_eq!(start, 0); Ok(first) }
        }, move || { let _ = tx.send(()); });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        youtube.poll();
        assert!(youtube.more && !youtube.more_busy);
        assert_eq!(youtube.rows.len(), PAGE);

        let (tx, rx) = mpsc::channel();
        youtube.load_more(move |_, _, start| {
            assert_eq!(start, PAGE);
            let mut rows = list(PAGE, PAGE * 2);
            rows.insert(0, Video { id: "v45".into(), title: "Repetida".into(), ..Default::default() });
            rows.pop();
            Ok(rows)
        }, move || { let _ = tx.send(()); });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        youtube.poll();
        assert!(youtube.more && !youtube.more_busy);
        assert_eq!(youtube.rows.len(), PAGE * 2 - 1);
        assert!(youtube.rows.iter().filter(|v| v.id == "v45").count() == 1);

        let (tx, rx) = mpsc::channel();
        youtube.load_more(move |_, _, start| { assert_eq!(start, PAGE * 2); Ok(list(100, 110)) }, move || { let _ = tx.send(()); });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        youtube.poll();
        assert!(!youtube.more && !youtube.more_busy);
        assert_eq!(youtube.rows.len(), PAGE * 2 - 1 + 10);
    }
}
