//! Qué versión hay, si es auténtica y cómo se instala.
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::{Read, Write}, path::{Path, PathBuf}, time::Duration};

/// Repositorio público donde se cuelgan las versiones.
pub const REPO: &str = "https://github.com/IviOlivos18/404hz";
/// Mitad pública de la clave de publicación. La secreta nunca sale del equipo de quien publica.
pub const KEY: &str = include_str!("../clave-publica.txt");
pub const PLATFORM: &str = if cfg!(all(target_os = "linux", target_arch = "x86_64")) { "linux-x86_64" } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) { "windows-x86_64" } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) { "macos-aarch64" } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) { "macos-x86_64" } else { "otra" };
const LARGEST: u64 = 600 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item { pub name: String, pub size: u64, pub sha256: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Manifest { pub version: String, pub notes: Vec<String>, pub files: BTreeMap<String, Item>, pub launcher_version: String, pub launcher: BTreeMap<String, Item> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Installed { pub version: String, pub file: String, pub before: Option<(String, String)>, pub skip: String }

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn unhex(s: &str) -> Option<Vec<u8>> { let s = s.trim(); if s.len() % 2 != 0 || !s.is_ascii() { return None; } (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect() }
fn parts(v: &str) -> Option<[u64; 3]> { let v: Vec<u64> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?; v.try_into().ok() }
pub fn newer(a: &str, b: &str) -> bool { match (parts(a), parts(b)) { (Some(a), Some(b)) => a > b, (Some(_), None) => true, _ => false } }
fn plain_name(n: &str) -> bool { !n.is_empty() && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) }

/// Solo se lee el contenido si la firma es buena.
pub fn open(bytes: &[u8], sig: &str, key: &str) -> Result<Manifest, String> {
    let bad = || "La información de la versión no es auténtica.".to_string();
    let k: [u8; 32] = unhex(key).and_then(|k| k.try_into().ok()).ok_or_else(bad)?; let s = Signature::from_slice(&unhex(sig).ok_or_else(bad)?).map_err(|_| bad())?;
    VerifyingKey::from_bytes(&k).map_err(|_| bad())?.verify_strict(bytes, &s).map_err(|_| bad())?;
    let m: Manifest = serde_json::from_slice(bytes).map_err(|_| "La información de la versión no se puede leer.".to_string())?;
    if parts(&m.version).is_none() || m.files.values().chain(m.launcher.values()).any(|f| !plain_name(&f.name) || f.size > LARGEST) { return Err(bad()); } Ok(m)
}

pub struct Place { pub root: PathBuf, over: Option<String> }
impl Place {
    pub fn new() -> Self { Self { root: std::env::var_os("HZ404_LAUNCHER_DATA").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| ".".into()).join("404hz-launcher")), over: std::env::var("HZ404_UPDATES").ok() } }
    fn latest(&self) -> String { self.over.clone().unwrap_or_else(|| format!("{REPO}/releases/latest/download")) }
    /// Los archivos se piden a su versión exacta, por si sale otra a mitad de la descarga.
    fn fixed(&self, v: &str) -> String { self.over.clone().unwrap_or_else(|| format!("{REPO}/releases/download/v{v}")) }
    pub fn installed(&self) -> Option<Installed> { let i: Installed = serde_json::from_slice(&fs::read(self.root.join("instalada.json")).ok()?).ok()?; self.root.join(&i.file).is_file().then_some(i) }
    fn save(&self, i: &Installed) -> Result<(), String> { let t = self.root.join("instalada.tmp"); fs::write(&t, serde_json::to_vec_pretty(i).unwrap()).and_then(|_| fs::rename(&t, self.root.join("instalada.json"))).map_err(|e| format!("No se pudo guardar la instalación: {e}")) }

    pub fn check(&self) -> Result<Manifest, String> {
        let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).timeout_connect(Some(Duration::from_secs(6))).build().into(); let base = self.latest();
        let get = |n: &str| -> Result<Vec<u8>, String> { let mut r = a.get(format!("{base}/{n}")).call().map_err(|e| match e { ureq::Error::StatusCode(404) => "Todavía no hay ninguna versión publicada.".to_string(), _ => "No hay conexión con el servidor de actualizaciones.".to_string() })?; let mut v = vec![]; r.body_mut().as_reader().take(1 << 20).read_to_end(&mut v).map_err(|_| "La conexión se cortó.".to_string())?; Ok(v) };
        let m = get("version.json")?; let s = get("version.json.sig")?; open(&m, &String::from_utf8_lossy(&s), KEY)
    }
    /// Baja a un archivo aparte; solo ocupa su sitio si mide y suma lo firmado.
    fn fetch(&self, m: &Manifest, f: &Item, to: &Path, step: &dyn Fn(f32) -> bool) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|e| e.to_string())?; let a: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(20))).timeout_per_read(Some(Duration::from_secs(30))).build().into();
        let mut r = a.get(format!("{}/{}", self.fixed(&m.version), f.name)).call().map_err(|_| "No se pudo empezar la descarga.".to_string())?; let part = to.with_extension("parte");
        let done = (|| { let mut o = fs::File::create(&part).map_err(|e| format!("No se pudo escribir en el disco: {e}"))?; let mut src = r.body_mut().as_reader(); let (mut sum, mut n, mut buf) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
            loop { let k = src.read(&mut buf).map_err(|_| "La descarga se cortó.".to_string())?; if k == 0 { break; } n += k as u64; if n > f.size { break; } sum.update(&buf[..k]); o.write_all(&buf[..k]).map_err(|e| format!("No se pudo escribir en el disco: {e}"))?; if !step(n as f32 / f.size.max(1) as f32) { return Err(String::new()); } }
            if n != f.size || hex(&sum.finalize()) != f.sha256 { return Err("La descarga llegó dañada. Inténtalo de nuevo.".into()); } o.sync_all().map_err(|e| e.to_string())?;
            #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&part, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?; } fs::rename(&part, to).map_err(|e| format!("No se pudo instalar: {e}")) })();
        if done.is_err() { let _ = fs::remove_file(&part); } done
    }
    /// Lo que toca bajar en este equipo, si toca algo.
    pub fn pending<'a>(&self, m: &'a Manifest) -> Result<Option<&'a Item>, String> { let i = self.installed(); if i.as_ref().is_some_and(|i| !newer(&m.version, &i.version) || i.skip == m.version) { return Ok(None); } match m.files.get(PLATFORM) { Some(f) => Ok(Some(f)), None if i.is_some() => Ok(None), None => Err("Todavía no hay versión para este sistema.".into()) } }
    pub fn install(&self, m: &Manifest, f: &Item, step: &dyn Fn(f32) -> bool) -> Result<(), String> {
        let file = format!("404Hz-{}{}", m.version, std::env::consts::EXE_SUFFIX); let to = self.root.join(&file); self.fetch(m, f, &to, step)?;
        let old = self.installed(); let drop = old.as_ref().and_then(|o| o.before.clone()); self.save(&Installed { version: m.version.clone(), file: file.clone(), before: old.map(|o| (o.version, o.file)), skip: String::new() })?;
        if let Some((_, f)) = drop && f != file && plain_name(&f) { let _ = fs::remove_file(self.root.join(f)); } Ok(())
    }
    /// Vuelve a la versión anterior y no insiste con la que falló.
    pub fn back(&self) -> Result<(), String> { let i = self.installed().ok_or("No hay nada instalado.")?; let (version, file) = i.before.ok_or("No hay una versión anterior guardada.")?; if !self.root.join(&file).is_file() { return Err("La versión anterior ya no está.".into()); } self.save(&Installed { version, file, before: None, skip: i.version }) }
    /// El propio lanzador también se renueva; se nota la próxima vez que se abra.
    pub fn renew(&self, m: &Manifest) -> Result<bool, String> {
        let Some(f) = m.launcher.get(PLATFORM).filter(|_| newer(&m.launcher_version, env!("CARGO_PKG_VERSION"))) else { return Ok(false) }; let me = std::env::current_exe().map_err(|e| e.to_string())?; let new = me.with_file_name("404Hz-Launcher.nuevo"); self.fetch(m, f, &new, &|_| true)?;
        if cfg!(windows) { let old = me.with_extension("viejo"); let _ = fs::remove_file(&old); fs::rename(&me, &old).map_err(|e| e.to_string())?; if let Err(e) = fs::rename(&new, &me) { let _ = fs::rename(&old, &me); return Err(e.to_string()); } } else { fs::rename(&new, &me).map_err(|e| e.to_string())?; } Ok(true)
    }
    /// Habla con la app abierta. None si no hay ninguna.
    fn say(&self, what: &str) -> Option<String> {
        #[derive(Deserialize)] struct Note { port: u16, token: String } let n: Note = serde_json::from_slice(&fs::read(self.root.join("abierta.json")).ok()?).ok()?;
        let mut s = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], n.port).into(), Duration::from_secs(1)).ok()?; s.set_read_timeout(Some(Duration::from_secs(3))).ok()?; s.write_all(format!("{} {what}\n", n.token).as_bytes()).ok()?; let mut r = String::new(); s.take(100).read_to_string(&mut r).ok()?; (!r.trim().is_empty()).then(|| r.trim().to_string())
    }
    /// «quieta», «sonando» o «grabando» si 404 Hz está abierta.
    pub fn running(&self) -> Option<String> { self.say("estado") }
    pub fn show(&self) { self.say("mostrar"); }
    /// Pide a la app que guarde y se cierre, y espera a que lo haga. Nunca la mata.
    pub fn close(&self) -> Result<(), String> { if self.say("cerrar").is_none() { return Ok(()); } for _ in 0..75 { std::thread::sleep(Duration::from_millis(200)); if self.running().is_none() { std::thread::sleep(Duration::from_millis(300)); return Ok(()); } } Err("404 Hz no se cerró. Ciérrala y pulsa Reintentar.".into()) }
    pub fn start(&self) -> Result<std::process::Child, String> { let i = self.installed().ok_or("No hay nada instalado.")?; let mut c = std::process::Command::new(self.root.join(&i.file)); if let Ok(me) = std::env::current_exe() { c.env("HZ404_LAUNCHER", me); } if let Some(h) = dirs::home_dir() { c.current_dir(h); } c.spawn().map_err(|e| format!("No se pudo abrir 404 Hz: {e}")) }
}

#[cfg(test)]
mod tests {
    use super::*; use ed25519_dalek::{Signer, SigningKey};
    #[test] fn versions() { assert!(newer("1.0.10", "1.0.9") && newer("2.0.0", "1.9.9")); assert!(!newer("1.0.0", "1.0.0") && !newer("1.0", "0.9.0") && !newer("0.9.9", "1.0.0")); }
    #[test] fn only_signed_manifests() {
        let k = SigningKey::from_bytes(&[7; 32]); let key = hex(k.verifying_key().as_bytes()); let mut m = Manifest { version: "1.2.3".into(), ..Default::default() }; let b = serde_json::to_vec(&m).unwrap(); let s = hex(&k.sign(&b).to_bytes()); assert_eq!(open(&b, &s, &key).unwrap(), m);
        let mut c = b.clone(); c[12] ^= 1; assert!(open(&c, &s, &key).is_err()); assert!(open(&b, &hex(&SigningKey::from_bytes(&[8; 32]).sign(&b).to_bytes()), &key).is_err()); assert!(open(&b, "zz", &key).is_err());
        m.files.insert("x".into(), Item { name: "../fuera".into(), ..Default::default() }); let b = serde_json::to_vec(&m).unwrap(); assert!(open(&b, &hex(&k.sign(&b).to_bytes()), &key).is_err());
    }
}
