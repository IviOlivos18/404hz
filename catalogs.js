// Catálogos de música libre (proceso principal): Jamendo, ccMixter e Internet Archive. Solo pistas con licencia Creative Commons o dominio público.
const MAX = 200 * 1024 * 1024, AUDIO = /\.(mp3|ogg|flac|wav|m4a|opus)$/i;
// En la app se usa la red de Chromium: admite cabeceras grandes, como las de ccMixter.
const { net } = require('electron'), pull = (u, o) => (net ? net.fetch(u, o) : fetch(u, o));
const get = async (u, ms = 20000) => {
  let r; try { r = await pull(u, { signal: AbortSignal.timeout(ms), headers: { 'User-Agent': '404Hz/1.0' } }); } catch (e) { throw new Error(e.name === 'TimeoutError' ? 'el servicio tardó demasiado' : 'no hay conexión con el servicio'); }
  if (!r.ok) throw new Error(`el servicio respondió ${r.status}`); return r;
};
const json = async (u) => (await get(u)).json();
const ccName = (u) => { const m = String(u || '').match(/creativecommons\.org\/(?:licenses\/([a-z-]+)|(publicdomain)\/(zero)?)/i); return m ? (m[1] ? `CC ${m[1].toUpperCase()}` : m[3] ? 'CC0' : 'Dominio público') : ''; };
const secs = (t) => (typeof t === 'number' ? t : /:/.test(t || '') ? String(t).split(':').reduce((a, x) => a * 60 + +x, 0) : +t || 0);
const text = (x) => (Array.isArray(x) ? x.join(', ') : String(x || ''));

// Jamendo se consulta a través de Openverse, que no exige cuenta.
const jam = (t) => ({ title: t.title, artist: t.creator || '', license: ccName(t.license_url) });
const jamendo = {
  async search(q) { const d = await json(`https://api.openverse.org/v1/audio/?source=jamendo&page_size=20&q=${encodeURIComponent(q)}`); return (d.results || []).filter((t) => ccName(t.license_url)).map((t) => ({ id: t.id, ...jam(t), dur: (t.duration || 0) / 1000 })); },
  async locate(id) {
    if (!/^[\da-f-]{36}$/.test(id)) throw new Error('pista no válida'); const t = await json(`https://api.openverse.org/v1/audio/${id}/`), u = new URL(t.url); if (!ccName(t.license_url)) throw new Error('la pista no tiene licencia libre');
    if (u.protocol !== 'https:' || !/(^|\.)jamendo\.com$/.test(u.hostname)) throw new Error('la descarga está en otro sitio'); return { url: u.href, ...jam(t), page: t.foreign_landing_url };
  },
};
// La API de ccMixter falla a ratos por https; la consulta (no la descarga) se repite por http.
// Con muchos resultados por página su servidor manda cabeceras enormes y la petición falla: se pide de 5 en 5.
const mix = async (q) => { let err; for (const p of ['https', 'http', 'https', 'http']) { try { return await json(`${p}://ccmixter.org/api/query?f=json&${q}`); } catch (e) { err = e; await new Promise((r) => setTimeout(r, 400)); } } throw err; };
const mixFile = (u) => (u.files || []).find((f) => /\.mp3$/i.test(f.file_name)) || (u.files || []).find((f) => AUDIO.test(f.file_name));
const ccmixter = {
  async search(q) {
    const l = (await Promise.all([0, 5, 10, 15].map((o) => mix(`limit=5&offset=${o}&search=${encodeURIComponent(q)}`).catch((e) => { if (!o) throw e; return []; })))).flat();
    return (Array.isArray(l) ? l : []).filter((u) => ccName(u.license_url) && mixFile(u)).map((u) => ({ id: String(u.upload_id), title: u.upload_name, artist: u.user_real_name || u.user_name, dur: secs(mixFile(u).file_format_info?.ps), bpm: +u.upload_extra?.bpm >= 40 && +u.upload_extra.bpm <= 250 ? +u.upload_extra.bpm : 0, license: ccName(u.license_url) }));
  },
  async locate(id) {
    if (!/^\d{1,9}$/.test(id)) throw new Error('pista no válida'); const [u] = await mix(`ids=${id}`), f = u && mixFile(u);
    if (!f || !ccName(u.license_url)) throw new Error('la pista ya no está disponible con licencia libre'); const url = new URL(f.download_url); if (!/(^|\.)ccmixter\.org$/.test(url.hostname)) throw new Error('la descarga está en otro sitio'); url.protocol = 'https:';
    return { url: url.href, title: u.upload_name, artist: u.user_real_name || u.user_name, license: ccName(u.license_url), page: u.file_page_url };
  },
};
const iaMeta = async (id) => {
  if (!/^[\w.-]{2,120}$/.test(id)) throw new Error('disco no válido'); const d = await json(`https://archive.org/metadata/${id}`), license = ccName(d.metadata?.licenseurl); if (!license) throw new Error('este disco no tiene licencia libre');
  const all = (d.files || []).filter((f) => AUDIO.test(f.name) && !/sample/i.test(f.format || '')), mp3 = all.filter((f) => /\.mp3$/i.test(f.name) && f.source === 'original'), any = mp3.length ? mp3 : all.filter((f) => /\.mp3$/i.test(f.name) && !/64Kbps/i.test(f.format)); const files = any.length ? any : all;
  return { d, license, files };
};
const archive = {
  async search(q) {
    const words = q.replace(/[^\p{L}\p{N}\s]/gu, ' ').trim(); if (!words) return [];
    const p = new URLSearchParams({ q: `(${words.split(/\s+/).join(' AND ')}) AND mediatype:audio AND collection:netlabels AND licenseurl:*creativecommons*`, rows: '25', output: 'json', 'sort[]': 'downloads desc' }); for (const f of ['identifier', 'title', 'creator', 'licenseurl']) p.append('fl[]', f);
    return ((await json(`https://archive.org/advancedsearch.php?${p}`)).response?.docs || []).filter((x) => ccName(x.licenseurl)).map((x) => ({ id: x.identifier, title: text(x.title), artist: text(x.creator), dur: 0, license: ccName(x.licenseurl), album: true }));
  },
  async album(id) { const { d, license, files } = await iaMeta(id); return files.slice(0, 100).map((f) => ({ id, file: f.name, title: f.title || f.name.split('/').pop().replace(/\.[^.]+$/, ''), artist: text(f.artist || f.creator || d.metadata.creator), dur: secs(f.length), license })); },
  async locate(id, file) {
    const { d, license, files } = await iaMeta(id), f = files.find((x) => x.name === file); if (!f) throw new Error('la pista ya no está en ese disco');
    return { url: `https://archive.org/download/${id}/${f.name.split('/').map(encodeURIComponent).join('/')}`, title: f.title || f.name.split('/').pop().replace(/\.[^.]+$/, ''), artist: text(f.artist || f.creator || d.metadata.creator), license, page: `https://archive.org/details/${id}` };
  },
};
const SITES = { jamendo, ccmixter, archive };
const site = (s) => { if (!Object.hasOwn(SITES, s)) throw new Error('plataforma desconocida'); return SITES[s]; };
const search = async (s, q) => site(s).search(q.slice(0, 120));
const album = async (s, id) => { if (!site(s).album) throw new Error('no es un disco'); return SITES[s].album(id); };
async function fetchTrack(s, id, file) {
  const t = await site(s).locate(id, file), r = await get(t.url, 240000); if (+r.headers.get('content-length') > MAX) throw new Error('el archivo es demasiado grande');
  const parts = []; let n = 0; for await (const c of r.body) { n += c.length; if (n > MAX) throw new Error('el archivo es demasiado grande'); parts.push(c); }
  const type = r.headers.get('content-type') || ''; if (/json|html/.test(type)) throw new Error('el servicio no entregó audio');
  const ext = (new URL(t.url).pathname.match(AUDIO) || [])[1] || (/flac/.test(type) ? 'flac' : /wav/.test(type) ? 'wav' : /ogg/.test(type) ? 'ogg' : /mp4|m4a|aac/.test(type) ? 'm4a' : 'mp3');
  return { name: `${s}-${id}${file ? `-${file.split('/').pop().replace(/\.[^.]+$/, '')}` : ''}.${ext}`, data: Buffer.concat(parts), title: t.title, artist: t.artist, license: t.license, url: t.page };
}
module.exports = { search, album, fetchTrack, ccName };
