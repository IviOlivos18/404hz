//! Discos externos: vigila cuándo se conectan y se quitan, y en Linux los abre si el escritorio no lo hace.
use std::{collections::HashSet, path::{Path, PathBuf}, sync::{Arc, Mutex, mpsc::{Receiver, channel}}, thread, time::Duration};

#[derive(Clone, PartialEq, Debug)]
pub struct Drive { pub name: String, pub path: PathBuf }
pub enum News { /// Los que hay ahora, cada vez que cambian.
    Now(Vec<Drive>), /// Uno que no se pudo abrir, y por qué.
    Failed(String, String), /// Carpetas elegidas por el usuario que ahora no están, porque su disco no está conectado.
    Away(HashSet<PathBuf>) }
/// Las de la carpeta personal no dependen de ningún disco.
pub fn outside(p: &Path) -> bool { !dirs::home_dir().is_some_and(|h| p.starts_with(h)) }
/// La raíz del disco donde está algo que no es de la carpeta personal: su letra, o su carpeta en /media, /run/media, /mnt o /Volumes.
pub fn disk(p: &Path) -> Option<PathBuf> {
    if !outside(p) { return None; } #[cfg(windows)] { p.ancestors().last().filter(|r| r.is_absolute()).map(Path::to_path_buf) }
    #[cfg(not(windows))] { let n = [("/run/media", 5), ("/media", 4), ("/mnt", 3), ("/Volumes", 3)].iter().find(|(r, _)| p.starts_with(r))?.1; let v: PathBuf = p.components().take(n).collect(); (v.components().count() == n && v != p).then_some(v) }
}
/// Por qué no abrió, dicho para quien está tocando.
pub fn reason(p: &Path, e: String) -> String { if p.is_file() { e } else if outside(p) { "su disco no está conectado".into() } else { "el archivo ya no está en su carpeta".into() } }
fn away(l: &Mutex<Vec<PathBuf>>) -> HashSet<PathBuf> { let l = l.lock().unwrap_or_else(|e| e.into_inner()).clone(); l.into_iter().filter(|p| outside(p) && !p.is_dir()).collect() }

/// Mira en otro hilo, para que un disco lento no pare la ventana. Solo avisa si algo cambia.
pub fn watch(chosen: Arc<Mutex<Vec<PathBuf>>>, wake: impl Fn() + Send + 'static) -> Receiver<News> {
    let (tx, rx) = channel(); thread::spawn(move || {
        let mut last = vec![]; let mut gone = None; #[cfg(target_os = "linux")] let mut tried = std::collections::HashSet::new();
        loop {
            let g = away(&chosen); if gone.as_ref() != Some(&g) { gone = Some(g.clone()); if tx.send(News::Away(g)).is_err() { return; } wake(); }
            #[cfg(target_os = "linux")] for (name, why) in linux::open_new(&mut tried) { if tx.send(News::Failed(name, why)).is_err() { return; } wake(); }
            let l = list(); if l != last { last = l.clone(); if tx.send(News::Now(l)).is_err() { return; } wake(); continue; }
            thread::sleep(Duration::from_secs(2));
        }
    }); rx
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")] #[test] fn cada_cancion_sabe_su_disco() {
        let d = |p: &str| disk(Path::new(p)); assert_eq!(d("/run/media/yo/MI DISCO/musica/a.mp3"), Some("/run/media/yo/MI DISCO".into())); assert_eq!(d("/mnt/x/a.mp3"), Some("/mnt/x".into())); assert_eq!(d("/opt/a.mp3"), None); assert_eq!(disk(&dirs::home_dir().unwrap().join("a.mp3")), None);
        assert_eq!(reason(Path::new("/run/media/yo/no-hay/a.mp3"), "x".into()), "su disco no está conectado");
    }
    #[test] fn una_carpeta_fijada_solo_esta_con_su_disco() {
        let d = std::env::temp_dir().join(format!("hz404-disco-{}", std::process::id())); let home = dirs::home_dir().unwrap().join("no-existe-404hz"); let l = Mutex::new(vec![d.clone(), home]);
        assert_eq!(away(&l), HashSet::from([d.clone()])); std::fs::create_dir(&d).unwrap(); assert!(away(&l).is_empty()); std::fs::remove_dir(&d).unwrap(); assert_eq!(away(&l).len(), 1);
    }
}
#[cfg(target_os = "linux")]
fn list() -> Vec<Drive> { linux::mounted(&linux::mounts()) }
#[cfg(windows)]
fn list() -> Vec<Drive> { let home = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()); ('D'..='Z').map(|c| format!("{c}:")).filter(|c| !c.eq_ignore_ascii_case(&home)).map(|c| Drive { path: format!("{c}\\").into(), name: format!("Unidad {c}") }).filter(|d| d.path.is_dir()).collect() }
/// El disco del sistema aparece en /Volumes como enlace: no cuenta.
#[cfg(not(any(target_os = "linux", windows)))]
fn list() -> Vec<Drive> { let mut v: Vec<Drive> = std::fs::read_dir("/Volumes").into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.')).map(|e| Drive { name: e.file_name().to_string_lossy().into_owned(), path: e.path() }).collect(); v.sort_by(|a, b| a.name.cmp(&b.name)); v }

#[cfg(target_os = "linux")]
mod linux {
    use super::Drive;
    use std::{collections::HashSet, fs, os::unix::ffi::OsStringExt, path::{Path, PathBuf}, process::{Command, Stdio}};
    /// Los espacios y acentos raros llegan como `\040`.
    fn plain(s: &str) -> PathBuf { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { if b[i] == b'\\' && let Some(n) = s.get(i + 1..i + 4).and_then(|x| u8::from_str_radix(x, 8).ok()) { o.push(n); i += 4; } else { o.push(b[i]); i += 1; } } std::ffi::OsString::from_vec(o).into() }
    pub fn parse(t: &str) -> Vec<(PathBuf, PathBuf)> { t.lines().filter_map(|l| { let mut w = l.split(' '); Some((plain(w.next()?), plain(w.next()?))) }).collect() }
    pub fn mounts() -> Vec<(PathBuf, PathBuf)> { parse(&fs::read_to_string("/proc/self/mounts").unwrap_or_default()) }
    /// Conectado por USB o extraíble (tarjetas SD).
    fn external(dev: &str) -> bool { let Ok(p) = fs::canonicalize(Path::new("/sys/class/block").join(dev)) else { return false }; p.components().any(|c| c.as_os_str().to_string_lossy().starts_with("usb")) || [Some(p.as_path()), p.parent()].into_iter().flatten().any(|p| fs::read_to_string(p.join("removable")).is_ok_and(|r| r.trim() == "1")) }
    pub fn mounted(m: &[(PathBuf, PathBuf)]) -> Vec<Drive> {
        let mut v: Vec<Drive> = vec![]; for (dev, at) in m { let Ok(d) = dev.strip_prefix("/dev") else { continue }; let system = at.parent().is_none() || ["/boot", "/efi", "/var", "/home", "/usr"].iter().any(|s| at == Path::new(s) || !s.eq(&"/home") && at.starts_with(s));
            if system || v.iter().any(|x| &x.path == at) || !(at.starts_with("/run/media") || at.starts_with("/media") || external(&d.to_string_lossy())) { continue; }
            v.push(Drive { name: at.file_name().unwrap_or_default().to_string_lossy().into_owned(), path: at.clone() }); }
        v.sort_by(|a, b| a.name.cmp(&b.name)); v
    }
    /// Nombre del disco si se puede abrir: con archivos, sin marca de «ignorar» y que no sea la partición de arranque.
    pub fn usable(udev: &str) -> Option<String> { let get = |k: &str| udev.lines().find_map(|l| l.strip_prefix("E:")?.strip_prefix(k)?.strip_prefix('=')); if get("ID_FS_USAGE") != Some("filesystem") || get("UDISKS_IGNORE") == Some("1") || get("ID_PART_ENTRY_TYPE") == Some("c12a7328-f81f-11d2-ba4b-00a0c93ec93b") { return None; } Some(get("ID_FS_LABEL").unwrap_or("sin nombre").replace('_', " ")) }
    /// Abre los recién conectados, una sola vez por conexión: si alguien lo expulsa a propósito, se respeta.
    pub fn open_new(tried: &mut HashSet<(String, String)>) -> Vec<(String, String)> {
        let (m, mut bad, mut here) = (mounts(), vec![], HashSet::new());
        for e in fs::read_dir("/sys/class/block").into_iter().flatten().flatten() {
            let dev = e.file_name().to_string_lossy().into_owned(); if ["loop", "sr", "zram", "dm-", "ram"].iter().any(|x| dev.starts_with(x)) || !external(&dev) { continue; }
            let Ok(p) = fs::canonicalize(e.path()) else { continue }; let num = fs::read_to_string(p.join("dev")).unwrap_or_default(); let Some(name) = fs::read_to_string(format!("/run/udev/data/b{}", num.trim())).ok().and_then(|t| usable(&t)) else { continue };
            // El número de conexión cambia cada vez que se enchufa, aunque se llame igual.
            let seq = [Some(p.as_path()), p.parent()].into_iter().flatten().find_map(|p| fs::read_to_string(p.join("diskseq")).ok()).unwrap_or_default(); let key = (dev.clone(), seq); here.insert(key.clone());
            let node = Path::new("/dev").join(&dev); if !tried.insert(key) || m.iter().any(|x| x.0 == node) { continue; }
            match Command::new("udisksctl").args(["mount", "-b"]).arg(&node).env("LC_ALL", "C").stdin(Stdio::null()).output() {
                Ok(o) if o.status.success() => {} Err(_) => bad.push((name, "falta el programa udisks2".into())),
                Ok(o) => { let t = String::from_utf8_lossy(&o.stderr); if t.contains("AlreadyMounted") { continue; } eprintln!("disco {dev}: {}", t.trim()); bad.push((name, if t.contains("NotAuthorized") { "el sistema no dio permiso" } else { "puede que no se expulsara bien la última vez; revísalo en el equipo donde lo usaste" }.into())); }
            }
        }
        tried.retain(|k| here.contains(k)); bad
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test] fn finds_mounted_drives() {
            let m = parse("/dev/nvme0n1p2 / ext4 rw 0 0\n/dev/nvme0n1p1 /boot/efi vfat rw 0 0\nproc /proc proc rw 0 0\n/dev/zz9 /run/media/ana/ADATA\\040HD720 ntfs3 rw 0 0\n/dev/loop0 /var/lib/snapd/snap/x squashfs ro 0 0\n");
            assert_eq!(mounted(&m), [Drive { name: "ADATA HD720".into(), path: "/run/media/ana/ADATA HD720".into() }]);
        }
        #[test] fn skips_what_is_not_for_music() {
            assert_eq!(usable("E:ID_FS_LABEL=ADATA_HD720\nE:ID_FS_USAGE=filesystem\n").as_deref(), Some("ADATA HD720"));
            for t in ["", "E:ID_FS_USAGE=crypto", "E:ID_FS_USAGE=filesystem\nE:UDISKS_IGNORE=1", "E:ID_FS_USAGE=filesystem\nE:ID_PART_ENTRY_TYPE=c12a7328-f81f-11d2-ba4b-00a0c93ec93b"] { assert_eq!(usable(t), None, "{t}"); }
        }
    }
}
