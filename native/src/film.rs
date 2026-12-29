//! Vídeo y formatos que el motor propio no abre (WMV, WMA, WEBM, MKV…). Los lee ffmpeg: el del equipo o el que instala la app.
use std::{collections::VecDeque, fs, io::Read, path::{Path, PathBuf}, process::{Child, ChildStdout, Command, Stdio}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed}}, thread, time::Duration};

pub const W: usize = 1280; pub const H: usize = 720; const FPS: f64 = 30.0; const SIZE: usize = W * H * 3 / 2;
const EXE: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

fn own() -> PathBuf { crate::library::Store::file().parent().map(PathBuf::from).unwrap_or_default().join("complementos").join(EXE) }
/// El ffmpeg que instaló la app o, si no, el del sistema.
pub fn ffmpeg() -> PathBuf { let p = own(); if p.is_file() { p } else { EXE.into() } }
fn hidden(p: &Path) -> Command { #[allow(unused_mut)] let mut c = Command::new(p); #[cfg(windows)] std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); c.stdin(Stdio::null()).stderr(Stdio::null()); c }
pub fn works(p: &Path) -> bool { hidden(p).arg("-version").stdout(Stdio::null()).status().is_ok_and(|s| s.success()) }

/// Sonido de un archivo que el motor propio no entiende, ya a la frecuencia pedida. Hasta `secs` segundos: descomprimido ocupa mucho.
pub fn sound(p: &Path, sr: u32, secs: u32) -> Result<(Vec<f32>, Vec<f32>), String> {
    let mut c = hidden(&ffmpeg()).args(["-v", "error", "-nostdin", "-i"]).arg(p).args(["-map", "0:a:0", "-t", &secs.to_string(), "-ac", "2", "-ar", &sr.to_string(), "-f", "f32le", "-"]).stdout(Stdio::piped()).spawn().map_err(|_| "falta el complemento de vídeo. Instálalo en la pestaña VÍDEO del mezclador".to_owned())?;
    let mut o = c.stdout.take().unwrap(); let (mut l, mut r) = (vec![], vec![]); let mut b = vec![0u8; 1 << 16]; let mut n = 0;
    loop { let k = o.read(&mut b[n..]).map_err(|e| e.to_string())?; if k == 0 { break; } n += k; let full = n / 8 * 8; for f in b[..full].chunks_exact(8) { l.push(f32::from_le_bytes(f[..4].try_into().unwrap())); r.push(f32::from_le_bytes(f[4..].try_into().unwrap())); } b.copy_within(full..n, 0); n -= full; }
    let _ = c.wait(); if l.is_empty() { return Err("el archivo no contiene audio".into()); } Ok((l, r))
}
/// Cuánto dura, en segundos, sin abrirlo entero.
pub fn length(p: &Path) -> Option<f64> {
    let o = hidden(&ffmpeg()).args(["-hide_banner", "-nostdin", "-i"]).arg(p).stderr(Stdio::piped()).output().ok()?; let s = String::from_utf8_lossy(&o.stderr).into_owned();
    let t = s.split("Duration: ").nth(1)?.split(',').next()?.to_owned(); t.split(':').try_fold(0.0, |a, x| x.trim().parse::<f64>().ok().map(|x| a * 60.0 + x)).filter(|x| *x > 0.0)
}
/// Lo mismo, por pedazos y ya en MP2: un concierto de una hora no cabe descomprimido en memoria. MP2 y no MP3 porque se convierte cuatro veces más rápido y así se llega antes al final.
pub fn stream(p: &Path) -> Result<(Box<dyn hz404_core::audio::MediaSource>, usize), String> {
    let mut c = hidden(&ffmpeg()).args(["-v", "error", "-nostdin", "-i"]).arg(p).args(["-map", "0:a:0", "-ac", "2", "-c:a", "mp2", "-b:a", if crate::library::is_video(p) { "256k" } else { "384k" }, "-f", "mp2", "-"]).stdout(Stdio::piped()).spawn().map_err(|_| "falta el complemento de vídeo. Instálalo en la pestaña VÍDEO del mezclador".to_owned())?;
    let out = c.stdout.take().unwrap(); Ok((hz404_core::audio::piped(Pipe { out, child: c }), 481))
}
struct Pipe { out: ChildStdout, child: Child }
impl Read for Pipe { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { self.out.read(b) } }
impl Drop for Pipe { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }

// ---- Instalación del complemento ----
const BASE: &str = "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/";
/// Archivo y huella de cada sistema: si la descarga no coincide, no se usa.
fn package() -> Option<(&'static str, &'static str)> { Some(match (std::env::consts::OS, std::env::consts::ARCH) {
    ("windows", "x86_64") => ("ffmpeg-win32-x64.gz", "8883a3dffbd0a16cf4ef95206ea05283f78908dbfb118f73c83f4951dcc06d77"),
    ("macos", "aarch64") => ("ffmpeg-darwin-arm64.gz", "8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa"),
    ("macos", "x86_64") => ("ffmpeg-darwin-x64.gz", "929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106"),
    ("linux", "x86_64") => ("ffmpeg-linux-x64.gz", "bfe8a8fc511530457b528c48d77b5737527b504a3797a9bc4866aeca69c2dffa"),
    _ => return None,
}) }
pub struct Setup { pub part: Arc<AtomicU32>, done: std::sync::mpsc::Receiver<Result<(), String>> }
impl Setup {
    pub fn start(wake: impl Fn() + Send + 'static) -> Self { let part = Arc::new(AtomicU32::new(0)); let (tx, done) = std::sync::mpsc::channel(); let p = part.clone(); thread::spawn(move || { let _ = tx.send(install(&p, &wake)); wake(); }); Self { part, done } }
    pub fn result(&self) -> Option<Result<(), String>> { self.done.try_recv().ok() }
}
fn install(part: &AtomicU32, wake: &impl Fn()) -> Result<(), String> {
    use sha2::{Digest, Sha256}; let (name, sum) = package().ok_or("No hay complemento para este sistema.")?; let disk = |e: std::io::Error| format!("No se pudo escribir en el disco: {e}");
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(20))).timeout_per_read(Some(Duration::from_secs(30))).build().into();
    let mut r = a.get(format!("{BASE}{name}")).call().map_err(|_| "No se pudo descargar. Revisa tu conexión.".to_string())?; let size = r.body().content_length().unwrap_or(30_000_000).max(1);
    let (mut data, mut buf) = (vec![], vec![0u8; 1 << 16]); { let mut src = r.body_mut().as_reader(); loop { let k = src.read(&mut buf).map_err(|_| "La descarga se cortó. Inténtalo de nuevo.".to_string())?; if k == 0 { break; } data.extend_from_slice(&buf[..k]); if data.len() > 60_000_000 { return Err("La descarga no es la esperada.".into()); } part.store((data.len() as u64 * 100 / size) as u32, Relaxed); wake(); } }
    if Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect::<String>() != sum { return Err("La descarga llegó dañada. Inténtalo de nuevo.".into()); }
    let to = own(); fs::create_dir_all(to.parent().unwrap()).map_err(disk)?; let tmp = to.with_file_name(format!("nuevo-{}{}", std::process::id(), if cfg!(windows) { ".exe" } else { "" }));
    { let mut o = fs::File::create(&tmp).map_err(disk)?; std::io::copy(&mut flate2::read::GzDecoder::new(&data[..]), &mut o).map_err(disk)?; }
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)).map_err(disk)?; }
    if !works(&tmp) { let _ = fs::remove_file(&tmp); return Err("El complemento no funciona en este equipo.".into()); } fs::rename(&tmp, &to).map_err(disk)
}

// ---- Imagen que persigue al audio ----
pub type Picture = (i64, Arc<Vec<u8>>);
#[derive(Default)]
struct Room { want: AtomicU64, len: AtomicI64, stop: AtomicBool, state: AtomicU8, film: Mutex<VecDeque<Picture>> }
/// Un hilo lee cuadros alrededor del punto que suena. Guarda dos segundos hacia atrás para loops y scratch.
pub struct Clip { room: Arc<Room>, looped: bool }
const BACK: usize = 60; const AHEAD: i64 = 12;
fn start(path: &Path, at: i64) -> Option<(Child, ChildStdout)> {
    let vf = format!("fps=30:start_time=0,scale={W}:{H}:force_original_aspect_ratio=decrease:out_color_matrix=bt709:out_range=tv,pad={W}:{H}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p");
    let mut c = hidden(&ffmpeg()).args(["-v", "error", "-nostdin", "-threads", "2", "-ss", &format!("{:.3}", at as f64 / FPS), "-i"]).arg(path).args(["-map", "0:V:0", "-an", "-vf", &vf, "-f", "rawvideo", "-"]).stdout(Stdio::piped()).spawn().ok()?; let o = c.stdout.take()?; Some((c, o))
}
impl Clip {
    pub fn open(path: PathBuf, at: f64, looped: bool, wake: impl Fn() + Send + 'static) -> Self {
        let room = Arc::new(Room::default()); room.want.store(at.to_bits(), Relaxed); let r = room.clone(); thread::spawn(move || run(&path, &r, looped, &wake)); Self { room, looped }
    }
    pub fn seek(&self, t: f64) { self.room.want.store(t.max(0.0).to_bits(), Relaxed); }
    /// El archivo no tiene imagen o no se puede leer.
    pub fn blind(&self) -> bool { self.room.state.load(Relaxed) == 2 }
    pub fn picture(&self) -> Option<Picture> { let w = wanted(&self.room, self.looped); let f = self.room.film.lock().unwrap(); f.iter().rev().find(|p| p.0 <= w).or(f.front()).cloned() }
}
impl Drop for Clip { fn drop(&mut self) { self.room.stop.store(true, Relaxed); } }
fn wanted(r: &Room, looped: bool) -> i64 { let w = (f64::from_bits(r.want.load(Relaxed)) * FPS + 1e-6) as i64; let n = r.len.load(Relaxed); if looped && n > 0 { w % n } else { w } }
fn run(path: &Path, room: &Room, looped: bool, wake: &impl Fn()) {
    let mut kid: Option<(Child, ChildStdout)> = None; let end = |k: &mut Option<(Child, ChildStdout)>| if let Some((mut c, _)) = k.take() { let _ = c.kill(); let _ = c.wait(); };
    let (mut next, mut from, mut ended, mut fresh, mut last) = (0i64, 0i64, false, true, 0i64);
    while !room.stop.load(Relaxed) {
        let want = wanted(room, looped); let front = room.film.lock().unwrap().front().map_or(from, |f| f.0); let first = if fresh { from } else { front };
        if kid.is_none() && !ended || want < first || !ended && want > next + 45 {
            end(&mut kid); from = if want < last { want - 30 } else { want }.max(0); next = from; (ended, fresh) = (false, true);
            kid = start(path, from); if kid.is_none() { room.state.store(2, Relaxed); return; }
        }
        last = want; if ended || next > want + AHEAD { thread::sleep(Duration::from_millis(4)); continue; }
        let mut b = vec![0u8; SIZE]; let got = kid.as_mut().is_some_and(|k| k.1.read_exact(&mut b).is_ok());
        if !got { end(&mut kid); ended = true; if next == 0 { room.state.store(2, Relaxed); return; } if next > from { room.len.store(next, Relaxed); } continue; }
        let mut f = room.film.lock().unwrap(); if fresh { f.clear(); fresh = false; } f.push_back((next, Arc::new(b))); while f.len() > BACK + AHEAD as usize { f.pop_front(); } drop(f); if room.state.swap(1, Relaxed) != 1 { wake(); } next += 1;
    }
    end(&mut kid);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Vídeo de prueba: el gris sube con el tiempo, así se sabe qué cuadro es.
    #[test]
    fn el_video_persigue_al_audio() {
        if !works(&ffmpeg()) { eprintln!("sin ffmpeg: no se prueba"); return; }
        let p = std::env::temp_dir().join(format!("hz404-{}.mkv", std::process::id())); let ok = hidden(&ffmpeg()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=black:size=320x180:rate=30,format=yuv420p,geq=lum='16+N/2':cb=128:cr=128", "-f", "lavfi", "-i", "sine=f=440:r=44100", "-t", "8", "-c:v", "ffv1", "-c:a", "pcm_s16le"]).arg(&p).status().unwrap(); assert!(ok.success());
        let c = Clip::open(p.clone(), 0.0, false, || {}); let mean = |t: f64| { c.seek(t); let w = (t * FPS + 1e-6) as i64; for _ in 0..600 { if let Some((i, b)) = c.picture() && i == w { return b[W * H / 2 + W / 2] as f64; } thread::sleep(Duration::from_millis(5)); } panic!("no llegó el cuadro {w}") };
        for t in [0.0, 0.5, 1.0, 5.0, 4.5, 1.0, 7.5] { let (v, e) = (mean(t), 16.0 + t * 15.0); assert!((v - e).abs() <= 2.5, "en {t} s: {v}, se esperaba {e}"); }
        let (l, r) = sound(&p, 48000, 900).unwrap(); assert!((l.len() as f64 / 48000.0 - 8.0).abs() < 0.05 && l.len() == r.len()); assert!(l.iter().fold(0f32, |a, v| a.max(v.abs())) > 0.05); drop(c); let _ = fs::remove_file(p);
    }
}
