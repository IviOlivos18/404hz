// Carpetas del equipo (proceso principal). Solo se puede leer dentro de las carpetas raíz: las habituales, las unidades externas y las que añade el usuario.
const fs = require('node:fs/promises'), path = require('node:path'), os = require('node:os');
const MEDIA = /\.(mp3|flac|wav|ogg|m4a|aac|opus|aiff?|mp4|webm|mov|m4v)$/i, MAX = 600 * 1024 * 1024;
let cfg = '', usual = [], extra = [];
async function init(dir, places) { cfg = path.join(dir, 'carpetas.json'); usual = places; try { const l = JSON.parse(await fs.readFile(cfg, 'utf8')); if (Array.isArray(l)) extra = l.filter((x) => typeof x === 'string'); } catch { /* aún no hay carpetas guardadas */ } }
const isDir = async (p) => { try { return (await fs.stat(p)).isDirectory(); } catch { return false; } };
async function drives() {
  if (process.platform === 'win32') { const l = 'DEFGHIJKLMNOPQRSTUVWXYZ'.split('').map((c) => `${c}:\\`), ok = await Promise.all(l.map(isDir)); return l.filter((_, i) => ok[i]).map((p) => ({ name: `Unidad ${p.slice(0, 2)}`, path: p })); }
  const out = []; for (const base of process.platform === 'darwin' ? ['/Volumes'] : [`/run/media/${os.userInfo().username}`, `/media/${os.userInfo().username}`]) {
    try { for (const e of await fs.readdir(base, { withFileTypes: true })) if (e.isDirectory()) out.push({ name: e.name, path: path.join(base, e.name) }); } catch { /* sin unidades montadas */ }
  } return out;
}
async function roots() {
  const seen = new Set(), out = [], put = async (r) => { if (r.path && !seen.has(r.path) && await isDir(r.path)) { seen.add(r.path); out.push(r); } };
  for (const r of usual) if (r.path !== os.homedir()) await put(r); for (const r of await drives()) await put(r); for (const p of extra) await put({ name: path.basename(p) || p, path: p, own: true }); return out;
}
async function inside(p) {
  const real = await fs.realpath(p); for (const r of await roots()) { const rel = path.relative(await fs.realpath(r.path), real); if (!rel || (rel !== '..' && !rel.startsWith(`..${path.sep}`) && !path.isAbsolute(rel))) return real; }
  throw new Error('esa carpeta no está en la lista');
}
async function list(p) {
  const dir = await inside(p), all = (await fs.readdir(dir, { withFileTypes: true })).filter((e) => e.name[0] !== '.'), by = (a, b) => a.name.localeCompare(b.name, 'es', { numeric: true });
  const files = await Promise.all(all.filter((e) => e.isFile() && MEDIA.test(e.name)).map(async (e) => { const f = path.join(dir, e.name); try { return { name: e.name, path: f, size: (await fs.stat(f)).size }; } catch { return null; } }));
  return { dirs: all.filter((e) => e.isDirectory()).map((e) => ({ name: e.name, path: path.join(dir, e.name) })).sort(by), files: files.filter(Boolean).sort(by) };
}
async function read(p) {
  const f = await inside(p), s = await fs.stat(f); if (!MEDIA.test(f) || !s.isFile()) throw new Error('no es un archivo de música'); if (s.size > MAX) throw new Error('archivo demasiado grande'); return { name: path.basename(f), data: await fs.readFile(f) };
}
const save = () => fs.writeFile(cfg, JSON.stringify(extra));
async function add(p) { if (!extra.includes(p)) { extra.push(p); await save(); } return roots(); }
async function remove(p) { extra = extra.filter((x) => x !== p); await save(); return roots(); }
module.exports = { init, roots, list, read, add, remove };
