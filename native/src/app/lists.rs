//! Listas de otros programas: M3U/M3U8 y la biblioteca XML de iTunes o Apple Music.
use super::*;
use std::fs;
pub struct Found { pub name: String, pub tracks: Vec<Track> }
fn unescape(s: &str) -> String { let b = s.as_bytes(); let mut o = vec![]; let mut i = 0; while i < b.len() { if b[i] == b'%' && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; } else { o.push(b[i]); i += 1; } } String::from_utf8_lossy(&o).into_owned() }
fn from_url(u: &str) -> Option<PathBuf> { let p = unescape(u.strip_prefix("file://")?.trim_start_matches("localhost")); Some(PathBuf::from(if cfg!(windows) { p.trim_start_matches('/').to_string() } else { p })) }
fn track(path: PathBuf, title: &str, artist: &str) -> Track { let size = fs::metadata(&path).map_or(0, |m| m.len()); Track { title: if title.is_empty() { path.file_stem().unwrap_or_default().to_string_lossy().into_owned() } else { title.into() }, artist: artist.into(), path, size, ..Default::default() } }
fn m3u(text: &str, from: &Path) -> Vec<Found> {
    let dir = from.parent().unwrap_or(Path::new("")); let mut info = String::new(); let mut v = vec![];
    for l in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some(x) = l.strip_prefix("#EXTINF:") { info = x.split_once(',').map_or(String::new(), |x| x.1.trim().into()); continue; } if l.is_empty() || l.starts_with('#') { continue; }
        let p = if l.starts_with("file:") { from_url(l) } else if l.starts_with("http") { None } else { Some(dir.join(if cfg!(windows) { l.to_string() } else { l.replace('\\', "/") })) };
        if let Some(p) = p.filter(|p| library::is_audio(p)) { let (a, t) = info.split_once(" - ").unwrap_or(("", &info)); v.push(track(p, t, a)); } info.clear();
    } vec![Found { name: from.file_stem().unwrap_or_default().to_string_lossy().into_owned(), tracks: v }]
}
fn itunes(xml: &str) -> Result<Vec<Found>, String> {
    type N<'a> = roxmltree::Node<'a, 'a>; fn get<'a>(d: N<'a>, k: &str) -> Option<N<'a>> { let mut it = d.children().filter(|n| n.is_element()); while let Some(n) = it.next() { let v = it.next()?; if n.text() == Some(k) { return Some(v); } } None }
    let doc = roxmltree::Document::parse_with_options(xml, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).map_err(|e| e.to_string())?; let top = doc.root_element().first_element_child().ok_or("biblioteca vacía")?; let mut all = HashMap::new(); let mut order = vec![];
    for d in get(top, "Tracks").ok_or("no parece una biblioteca de iTunes")?.children().filter(|n| n.has_tag_name("dict")) { let s = |k| get(d, k).and_then(|n| n.text()).unwrap_or(""); if let Some(p) = from_url(s("Location")).filter(|p| library::is_audio(p)) { let t = track(p, s("Name"), s("Artist")); order.push(t.clone()); all.insert(s("Track ID").to_string(), t); } }
    let mut v: Vec<Found> = get(top, "Playlists").into_iter().flat_map(|a| a.children().filter(|n| n.has_tag_name("dict")).collect::<Vec<_>>()).map(|p| Found { name: get(p, "Name").and_then(|n| n.text()).unwrap_or("Lista").into(), tracks: get(p, "Playlist Items").into_iter().flat_map(|a| a.children().filter(|n| n.has_tag_name("dict")).collect::<Vec<_>>()).filter_map(|i| all.get(get(i, "Track ID")?.text()?).cloned()).collect() }).filter(|l| !l.tracks.is_empty()).collect();
    if v.is_empty() { v.push(Found { name: "Biblioteca de iTunes".into(), tracks: order }); } Ok(v)
}
pub fn read(p: &Path) -> Result<Vec<Found>, String> {
    let b = fs::read(p).map_err(|e| e.to_string())?; let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase(); let text = String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect());
    let mut v = if ext == "xml" { itunes(&text)? } else { m3u(&text, p) }; for l in &mut v { l.tracks.retain(|t| t.size > 0); } v.retain(|l| !l.tracks.is_empty()); if v.is_empty() { Err("no hay canciones que sigan en este equipo".into()) } else { Ok(v) }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn reads_m3u_and_itunes() {
        let d = std::env::temp_dir().join(format!("hz404-listas-{}", std::process::id())); fs::create_dir_all(d.join("a b")).unwrap(); fs::write(d.join("a b/ñu.mp3"), "x").unwrap(); fs::write(d.join("l.m3u8"), "#EXTM3U\n#EXTINF:12,Ana - Luz\na b/ñu.mp3\nfalta.mp3\nhttp://x/y.mp3\n").unwrap(); let l = read(&d.join("l.m3u8")).unwrap(); assert_eq!((l[0].tracks.len(), l[0].tracks[0].title.as_str(), l[0].tracks[0].artist.as_str()), (1, "Luz", "Ana"));
        fs::write(d.join("i.xml"), format!("<?xml version=\"1.0\"?><!DOCTYPE plist PUBLIC \"a\" \"b\"><plist><dict><key>Tracks</key><dict><key>7</key><dict><key>Track ID</key><integer>7</integer><key>Name</key><string>Sol &amp; Mar</string><key>Location</key><string>file://localhost{}/a%20b/%C3%B1u.mp3</string></dict></dict><key>Playlists</key><array><dict><key>Name</key><string>Boda</string><key>Playlist Items</key><array><dict><key>Track ID</key><integer>7</integer></dict></array></dict></array></dict></plist>", d.display())).unwrap(); let l = read(&d.join("i.xml")).unwrap(); assert_eq!((l[0].name.as_str(), l[0].tracks[0].title.as_str()), ("Boda", "Sol & Mar")); fs::remove_dir_all(d).unwrap();
    } }
