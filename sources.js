// Fuentes de música: listas locales y búsqueda de metadatos en YouTube.
const { execFile } = require('node:child_process');
const fs = require('node:fs/promises'), path = require('node:path');
const { fileURLToPath } = require('node:url');
const MEDIA = /\.(mp3|flac|wav|ogg|m4a|aac|opus|aiff?|mp4|webm|mov|m4v)$/i, MAX = 600 * 1024 * 1024;
const known = new Set(); // solo se leen archivos que aparecen en una lista elegida por el usuario

const plain = (s) => s.replace(/&#x([0-9a-f]+);/gi, (_, h) => String.fromCodePoint(parseInt(h, 16))).replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(+n)).replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, '&');
function itunes(xml) {
  const cut = xml.search(/<key>Playlists<\/key>/), head = cut < 0 ? xml : xml.slice(0, cut), tail = cut < 0 ? '' : xml.slice(cut), tracks = new Map();
  for (const [, d] of head.matchAll(/<key>\d+<\/key>\s*<dict>([\s\S]*?)<\/dict>/g)) {
    const get = (k) => { const m = d.match(new RegExp(`<key>${k}</key>\\s*<(?:string|integer)>([\\s\\S]*?)</`)); return m ? plain(m[1]) : ''; }, loc = get('Location');
    if (!loc.startsWith('file:')) continue; let file; try { file = fileURLToPath(loc.replace('file://localhost/', 'file:///')); } catch { continue; }
    if (MEDIA.test(file)) tracks.set(get('Track ID'), { file, title: get('Name') || path.basename(file), artist: get('Artist') });
  }
  const lists = tail.split(/<key>Playlist ID<\/key>/).slice(1).map((p, i, all) => {
    const before = i ? all[i - 1] : tail.split(/<key>Playlist ID<\/key>/)[0], name = (p.split('<key>Playlist Items</key>')[0].match(/<key>Name<\/key>\s*<string>([\s\S]*?)<\/string>/) || before.slice(Math.max(0, before.lastIndexOf('</array>'))).match(/<key>Name<\/key>\s*<string>([\s\S]*?)<\/string>/) || [])[1];
    return { name: plain(name || 'Lista'), tracks: [...p.matchAll(/<key>Track ID<\/key>\s*<integer>(\d+)</g)].map((m) => tracks.get(m[1])).filter(Boolean) };
  }).filter((l) => l.tracks.length);
  return lists.length ? lists : [{ name: 'Biblioteca', tracks: [...tracks.values()] }];
}
function m3u(text, from) {
  const tracks = []; let info = '';
  for (const raw of text.replace(/^\uFEFF/, '').split(/\r?\n/)) {
    const l = raw.trim(); if (l.startsWith('#EXTINF:')) { info = l.slice(l.indexOf(',') + 1); continue; } if (!l || l[0] === '#') continue;
    let file; try { file = l.startsWith('file:') ? fileURLToPath(l) : /^https?:/i.test(l) ? null : path.resolve(path.dirname(from), l); } catch { file = null; }
    if (file && MEDIA.test(file)) { const m = info.match(/^(.+?) - (.+)$/); tracks.push({ file, title: m ? m[2] : info || path.basename(file), artist: m ? m[1] : '' }); } info = '';
  }
  return [{ name: path.basename(from).replace(/\.[^.]+$/, ''), tracks }];
}
async function readList(file) {
  const buf = await fs.readFile(file), text = /\.m3u$/i.test(file) && buf.toString('utf8').includes('\uFFFD') ? buf.toString('latin1') : buf.toString('utf8');
  const lists = /\.xml$/i.test(file) ? itunes(text) : m3u(text, file); lists.forEach((l) => l.tracks.forEach((t) => known.add(t.file))); return lists.filter((l) => l.tracks.length);
}
async function readTrack(file) {
  if (!known.has(file)) throw new Error('archivo fuera de la lista'); const s = await fs.stat(file); if (!s.isFile() || s.size > MAX) throw new Error('archivo demasiado grande'); return { name: path.basename(file), data: await fs.readFile(file) };
}

// ---- YouTube ----
const run = (bin, args, timeout = 45000) => new Promise((res, rej) => execFile(bin, args, { timeout, maxBuffer: 1 << 26, windowsHide: true }, (e, out, err) => {
  if (!e) return res(out); rej(new Error(e.code === 'ENOENT' ? 'no encuentro yt-dlp; instálalo o indica su ruta' : e.killed ? 'yt-dlp tardó demasiado' : (err.split('\n').find((l) => l.startsWith('ERROR')) || 'yt-dlp falló').slice(0, 220)));
}));
const BASE = ['--ignore-config', '--no-warnings', '--simulate'];
const VIDEO_ID = /^[A-Za-z0-9_-]{11}$/;
function link(u) {
  let x;
  try { x = new URL(u); } catch { throw new Error('el enlace no es válido'); }
  const h = x.hostname.replace(/^(www|m|music)\./, '');
  const id = h === 'youtu.be' ? x.pathname.split('/')[1] : h === 'youtube.com'
    ? x.searchParams.get('v') || x.pathname.match(/^\/(?:shorts|live|embed)\/([A-Za-z0-9_-]+)\/?$/)?.[1] : null;
  if (!['http:', 'https:'].includes(x.protocol) || !VIDEO_ID.test(id || '')) throw new Error('usa el enlace de un vídeo de YouTube');
  return `https://www.youtube.com/watch?v=${id}`;
}
const version = async (bin) => (await run(bin, ['--version'], 15000)).trim();
const searches = new Map(), pending = new Map(), SEARCH_TTL = 5 * 60 * 1000, SEARCH_LIMIT = 30;
const musicTerms = ['official music video', 'official audio', '"Provided to YouTube"', 'lyrics', ''];
const isMusicResult = (row) => {
  const text = `${row.title} ${row.artist}`.toLowerCase();
  const skip = ['concert', 'reaction', 'interview', 'documentary', 'tutorial', 'podcast', 'gameplay', 'news', 'trailer', 'full album', 'continuous mix', 'nonstop', 'live at ', 'live from ', ' en vivo'];
  return row.dur >= 60 && row.dur <= 1800 && !skip.some((term) => text.includes(term))
    && !/\b(cover|karaoke|unboxing|vlog|episode|review)\b/.test(text);
};
const musicScore = (row) => {
  const text = `${row.title} ${row.artist}`.toLowerCase();
  return (text.includes('official music video') || text.includes('video oficial') ? 8 : 0)
    + (text.includes('official audio') || text.includes('audio oficial') ? 7 : 0)
    + (text.includes('provided to youtube') ? 7 : 0)
    + (text.includes('lyrics') || text.includes('letra') ? 4 : 0)
    + (text.includes(' - topic') ? 5 : 0);
};
async function search(bin, q) {
  q = q.trim();
  if (!q || q.length > 500) throw new Error('escribe un título o pega un enlace de YouTube');
  const exact = /^https?:\/\//i.test(q);
  const input = exact ? link(q) : q;
  const key = JSON.stringify([bin, input]), now = Date.now(), cached = searches.get(key);
  if (cached && cached.until > now) return cached.rows;
  if (pending.has(key)) return pending.get(key);
  const request = (async () => {
    const terms = exact ? [input] : musicTerms.map((suffix) => `ytsearch15:${input}${suffix ? ` ${suffix}` : ''}`);
    const replies = await Promise.allSettled(terms.map((term) => run(bin, [...BASE, ...(exact ? ['--no-playlist', '--ignore-no-formats-error'] : ['--flat-playlist']), '-J', '--', term], 22000)));
    if (replies.every((reply) => reply.status === 'rejected')) throw replies[0].reason;
    const byId = new Map();
    for (const reply of replies) {
      if (reply.status !== 'fulfilled') continue;
      const r = JSON.parse(reply.value);
      const entries = exact ? [r] : r.entries || [];
      for (const e of entries.filter((item) => VIDEO_ID.test(item?.id || '')).map((item) => ({
        id: item.id, title: item.title || item.id, artist: item.channel || item.uploader || '', dur: item.duration || 0,
      })).filter((item) => exact || isMusicResult(item))) if (!byId.has(e.id)) byId.set(e.id, e);
    }
    const rows = [...byId.values()].sort((a, b) => musicScore(b) - musicScore(a));
    for (const [k, cached] of searches) if (cached.until <= Date.now()) searches.delete(k);
    searches.set(key, { rows, until: Date.now() + SEARCH_TTL });
    if (searches.size > SEARCH_LIMIT) searches.delete(searches.keys().next().value);
    return rows;
  })().finally(() => pending.delete(key));
  pending.set(key, request);
  return request;
}
module.exports = { readList, readTrack, version, search, itunes, m3u, link };
