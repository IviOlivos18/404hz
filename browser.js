// Navegador de música: carpetas, listas, búsquedas guardadas, discos, plataformas y vistas.
// Solo define; app.js lo pone en marcha con initBrowser() cuando ya existen los platos y los mandos.
const readSaved = (k, d) => { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } };
const keep = (k, v) => localStorage.setItem(k, JSON.stringify(v));
const make = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };

// ---------- Búsqueda ----------
const flat = (s) => String(s || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/♯/g, '#').replace(/♭/g, 'b').toLowerCase();
// Admite palabras sueltas y filtros: bpm:120-128, bpm:>125, tono:mim, artista:ana, titulo:"dos palabras"
function matcher(q) {
  const tests = (flat(q).match(/(?:\w+:)?"[^"]*"|\S+/g) || []).map((w) => {
    const m = w.match(/^(bpm|tono|artista|titulo):(.*)$/), v = (m ? m[2] : w).replace(/"/g, ''); if (!v) return () => true;
    if (m?.[1] === 'bpm') { const r = v.match(/^(\d+(?:\.\d+)?)-(\d+(?:\.\d+)?)$/), c = v.match(/^([<>])(\d+(?:\.\d+)?)$/), n = parseFloat(v); const [lo, hi] = r ? [+r[1], +r[2]] : c ? (c[1] === '>' ? [+c[2], 1e9] : [1, +c[2]]) : [n - 1, n + 1]; return (t) => t.bpm >= lo && t.bpm <= hi; }
    if (m?.[1] === 'tono') return (t) => flat(t.key) === v; if (m) return (t) => flat(m[1] === 'artista' ? t.artist : t.title).includes(v);
    return (t) => flat(`${t.title} ${t.artist} ${t.key || ''}`).includes(v);
  });
  return (t) => tests.every((f) => f(t));
}
const NOTES = ['do', 'do#', 're', 'mib', 'mi', 'fa', 'fa#', 'sol', 'lab', 'la', 'sib', 'si'];
function wheel(key) { const k = flat(key), minor = k.endsWith('m'), pc = NOTES.indexOf(minor ? k.slice(0, -1) : k); return pc < 0 ? null : { n: (((pc + (minor ? 3 : 0)) * 7) % 12 + 7) % 12, minor }; }
function keysMatch(a, b) { const x = wheel(a), y = wheel(b); if (!x || !y) return false; const d = (x.n - y.n + 12) % 12; return d === 0 || (x.minor === y.minor && (d === 1 || d === 11)); }
// Diferencia de tempo contando mitad y doble: 0 es igual.
const tempoGap = (a, b) => (a && b ? Math.min(...[0.5, 1, 2].map((k) => Math.abs(a * k / b - 1))) : 1);

// ---------- Carpetas ----------
let folder = { k: 'all' }, lastFolder = { k: 'all' }, diskTracks = [], roots = [], treeSig = '', naming = false;
let myLists = readSaved('hz404.lists', []), smart = readSaved('hz404.smart', []), pins = readSaved('hz404.pins', []), tints = readSaved('hz404.tints', {});
const kids = new Map(), opened = new Set(), shut = new Set(readSaved('hz404.shut', []));
const SITES = [['all', 'Todas las plataformas'], ['jamendo', 'Jamendo'], ['ccmixter', 'ccMixter'], ['archive', 'Internet Archive'], ['youtube', 'YouTube']];
const byId = (id) => tracks.find((t) => t.id === id) || diskTracks.find((t) => t.id === id);
const allLists = () => [...new Set([...myLists, ...tracks.flatMap((t) => t.lists || [])])].sort((a, b) => a.localeCompare(b, 'es'));
const FIXED = { all: 'Toda la música', recent: 'Recién añadidas', match: 'Combinan con lo que suena', video: 'Vídeos' };
const nameOf = (f) => FIXED[f.k] || (f.k === 'site' ? SITES.find(([k]) => k === f.v)?.[1] : f.k === 'disk' ? f.v.split(/[\\/]/).filter(Boolean).pop() : f.v) || f.v;
function togglePin(f) { pins = pins.some((x) => same(x, f)) ? pins.filter((x) => !same(x, f)) : [...pins, { k: f.k, v: f.v }]; keep('hz404.pins', pins); renderTree(); }
const dropPins = (test) => { pins = pins.filter((f) => !test(f)); keep('hz404.pins', pins); for (const k of Object.keys(tints)) { const i = k.indexOf(':'); if (test({ k: k.slice(0, i), v: k.slice(i + 1) })) delete tints[k]; } keep('hz404.tints', tints); };
// Color de cada carpeta: se elige con clic derecho o con el punto que sale al pasar por encima.
const tintKey = (f) => `${f.k}:${f.v ?? ''}`; let tinting = null;
function setTint(f, c) { if (c) tints[tintKey(f)] = c; else delete tints[tintKey(f)]; keep('hz404.tints', tints); renderTree(); }
function openTint(f, x, y) {
  tinting = f; const m = $('#folder-colors'), now = tints[tintKey(f)]; $('#cname').textContent = nameOf(f);
  $('#cset').replaceChildren(...[...CUES, ''].map((c, i) => { const b = make('button', { textContent: c ? '' : 'Sin color', onclick: () => { setTint(f, c); m.hidePopover(); } }); if (c) { b.style.background = c; b.setAttribute('aria-label', `Color ${i + 1}`); } b.classList.toggle('on', !!c && c === now); return b; }));
  $('#cown').value = now || CUES[0]; m.showPopover(); m.style.left = `${Math.min(x, innerWidth - m.offsetWidth - 8)}px`; m.style.top = `${Math.min(y, innerHeight - m.offsetHeight - 8)}px`;
}
const openSite = (id) => { if (id === 'youtube') return openYoutubePane(); $('#ysite').value = id; showTab('src'); $('#yq').focus(); };
const same = (a, b) => a.k === b.k && a.v === b.v;
function inFolder() {
  if (folder.k === 'disk') return diskTracks.map((t) => tracks.find((x) => x.id === t.id) || t);
  const now = Date.now(), ref = (D.find((d) => d.playing) || D.find((d) => d.loaded))?.track, s = folder.k === 'smart' ? matcher(folder.v) : null;
  const ok = { recent: (t) => t.added > now - 30 * 864e5, video: (t) => t.video, match: (t) => ref && t.id !== ref.id && tempoGap(t.bpm, ref.bpm) < 0.06 && keysMatch(t.key, ref.key), list: (t) => t.lists?.includes(folder.v), smart: s }[folder.k];
  return ok ? tracks.filter(ok) : tracks;
}
function openFolder(f) { if (f.k !== 'disk') { scanNo++; $('#scan').textContent = ''; } if (!same(f, folder)) lastFolder = folder; folder = f; showTab('music'); $('#search').value = ''; renderRows(); }
async function openDisk(p) {
  try { const l = await ask(host.diskList(p)); kids.set(p, l.dirs); diskTracks = l.files.map((f) => { const base = f.name.replace(/\.[^.]+$/, ''), m = base.match(/^(.+?) - (.+)$/); return { id: `${f.name}|${f.size}`, disk: f.path, title: m ? m[2] : base, artist: m ? m[1] : '', video: /\.(mp4|mov|m4v)$/i.test(f.name) }; }); opened.add(p); openFolder({ k: 'disk', v: p }); scanDisk(); renderRows(); }
  catch (e) { status(`No se pudo abrir la carpeta: ${e.message}`); refreshRoots(); }
}
const refreshRoots = async () => { try { roots = await ask(host.diskRoots()); } catch { roots = []; } renderTree(); };
// Mide BPM, tono y duración de la carpeta abierta, de una en una, y lo recuerda por nombre y tamaño.
const scanned = readSaved('hz404.scan', {}), measured = new Map(); let scanNo = 0; // measured: análisis completo, para no repetirlo al cargar
async function scanDisk() {
  const no = ++scanNo, todo = diskTracks.filter((t) => { if (scanned[t.id]) [t.bpm, t.key, t.dur] = scanned[t.id]; return !scanned[t.id] && !tracks.some((x) => x.id === t.id); }); if (!todo.length) return; let last = 0;
  for (const [i, t] of todo.entries()) {
    while (D.some((d) => d.loading) || entering.size || opening.size) await new Promise((r) => setTimeout(r, 250)); // cargar un plato va primero
    if (no !== scanNo || folder.k !== 'disk') return; $('#scan').textContent = `Midiendo BPM: ${i + 1} de ${todo.length}`;
    try { const r = await measure(fileOf(await ask(host.diskRead(t.disk)))); Object.assign(t, { bpm: r.bpm, key: r.key, dur: r.dur }); measured.set(t.id, r); if (measured.size > 200) measured.delete(measured.keys().next().value); scanned[t.id] = [Math.round(r.bpm * 100) / 100, r.key, Math.round(r.dur * 10) / 10]; } catch { t.bad = true; }
    if (no !== scanNo) return; if (i === todo.length - 1 || performance.now() - last > 1500) { last = performance.now(); if (folder.k === 'disk') renderRows(); const k = Object.keys(scanned); k.slice(0, Math.max(0, k.length - 8000)).forEach((x) => delete scanned[x]); keep('hz404.scan', scanned); }
  } $('#scan').textContent = '';
}
// Una pista de disco entra en la biblioteca la primera vez que se usa: ahí se analiza y guarda sus cues.
const entering = new Map();
function fromDisk(t) {
  const had = tracks.find((x) => x.id === t.id); if (had || !t.disk) return Promise.resolve(had || t);
  if (!entering.has(t.id)) entering.set(t.id, (async () => { try { status(`Abriendo ${t.title}…`); const r = await ask(host.diskRead(t.disk)); return (await importFiles([fileOf(r)]))[0] || null; } catch (e) { status(`No se pudo abrir ${t.title}: ${e.message}`); return null; } finally { entering.delete(t.id); } })());
  return entering.get(t.id);
}
async function addToList(t, name) { t = t && await fromDisk(t); if (!t) return; if (!t.lists?.includes(name)) { (t.lists ||= []).push(name); saveTrack(t); } renderRows(); status(`${t.title} está en ${name}`); }
function dropTracks(el, fn) {
  el.addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('text/hz404')) { e.preventDefault(); e.stopPropagation(); el.classList.add('over-drop'); } });
  el.addEventListener('dragleave', () => el.classList.remove('over-drop'));
  el.addEventListener('drop', (e) => { el.classList.remove('over-drop'); const id = e.dataTransfer.getData('text/hz404'); if (id) { e.preventDefault(); e.stopPropagation(); fn(byId(id)); } });
}
function renderTree() {
  const lists = allLists(), sig = JSON.stringify([folder, lists, smart, pins, tints, roots, [...opened], [...shut], naming, [...kids.keys()], lists.map((l) => tracks.filter((t) => t.lists?.includes(l)).length)]); if (sig === treeSig) return; treeSig = sig;
  const out = [], hadFocus = document.activeElement?.closest?.('#tree') && document.activeElement.dataset.key;
  const group = (id, name) => { const open = !shut.has(id), b = make('button', { className: 'tg', textContent: name }); b.dataset.key = `g:${id}`; b.setAttribute('aria-expanded', open); b.onclick = () => { open ? shut.add(id) : shut.delete(id); keep('hz404.shut', [...shut]); renderTree(); }; out.push(b); return open; };
  const node = (name, f, { depth = 0, note = '', open, go, del, tip, pinned } = {}) => {
    const b = make('button', { className: 'tn', title: tip || name }), on = same(f, folder); b.dataset.key = `${pinned ? 'pin:' : ''}${f.k}:${f.v ?? ''}`; b.style.setProperty('--d', depth); b.classList.toggle('on', on); if (on) b.setAttribute('aria-current', 'true'); if (open != null) b.setAttribute('aria-expanded', open);
    b.append(make('span', { textContent: name }), make('small', { textContent: note })); b.onclick = go || (() => openFolder(f)); const isPin = pins.some((x) => same(x, f)), tint = tints[tintKey(f)], dot = make('button', { className: `tc${tint ? ' on' : ''}`, title: `Color de ${name}`, onclick: (e) => { const r = e.currentTarget.getBoundingClientRect(); openTint(f, r.right + 4, r.top); } }), row = make('div', { className: 'tr1' }, b, dot, make('button', { className: `tp${isPin ? ' on' : ''}`, textContent: isPin ? '★' : '☆', title: isPin ? `Quitar ${name} de Fijadas` : `Fijar ${name} arriba`, onclick: () => togglePin(f) })); if (tint) { row.classList.add('tinted'); row.style.setProperty('--t', tint); } row.oncontextmenu = (e) => { e.preventDefault(); openTint(f, e.clientX, e.clientY); }; if (del && on) row.append(make('button', { className: 'tx', textContent: '×', title: del[0], onclick: del[1] })); out.push(row); return b;
  };
  if (pins.length && group('pins', 'Fijadas')) for (const f of pins) { const b = node(nameOf(f), f, { pinned: true, tip: f.k === 'disk' ? f.v : '', go: () => (f.k === 'disk' ? openDisk(f.v) : f.k === 'site' ? openSite(f.v) : openFolder({ ...f })) }); if (!host && ['disk', 'site'].includes(f.k)) b.disabled = true; if (f.k === 'list') dropTracks(b, (t) => addToList(t, f.v)); }
  if (group('lib', 'Biblioteca')) { node('Toda la música', { k: 'all' }); node('Recién añadidas', { k: 'recent' }, { tip: 'Añadidas en los últimos 30 días' }); node('Combinan con lo que suena', { k: 'match' }, { tip: 'Tempo y tono compatibles con el plato que suena' }); node('Vídeos', { k: 'video' }); }
  if (group('lists', 'Listas')) {
    for (const l of lists) dropTracks(node(l, { k: 'list', v: l }, { note: String(tracks.filter((t) => t.lists?.includes(l)).length), del: ['Borrar la lista; las pistas siguen en la biblioteca', () => { dropPins((f) => f.k === 'list' && f.v === l); myLists = myLists.filter((x) => x !== l); keep('hz404.lists', myLists); for (const t of tracks) if (t.lists?.includes(l)) { t.lists = t.lists.filter((x) => x !== l); saveTrack(t); } openFolder({ k: 'all' }); }] }), (t) => addToList(t, l));
    if (naming) { const i = make('input', { className: 'tname', placeholder: 'Nombre de la lista', maxLength: 60 }), done = (ok) => { if (!naming) return; naming = false; const v = i.value.trim(); if (ok && v) { if (!allLists().includes(v)) { myLists.push(v); keep('hz404.lists', myLists); } openFolder({ k: 'list', v }); } else renderTree(); }; i.onkeydown = (e) => { e.stopPropagation(); if (e.key === 'Enter') done(true); if (e.key === 'Escape') done(false); }; i.onblur = () => done(true); out.push(i); setTimeout(() => i.focus()); }
    else out.push(make('button', { className: 'tadd', textContent: 'Nueva lista', onclick: () => { naming = true; renderTree(); } }));
  }
  if (group('smart', 'Carpetas de búsqueda')) {
    for (const q of smart) node(q, { k: 'smart', v: q }, { del: ['Borrar esta carpeta de búsqueda', () => { dropPins((f) => f.k === 'smart' && f.v === q); smart = smart.filter((x) => x !== q); keep('hz404.smart', smart); openFolder({ k: 'all' }); }] });
    if (!smart.length) out.push(make('p', { className: 'thint', textContent: 'Busca algo, por ejemplo bpm:120-128, y pulsa Guardar búsqueda.' }));
  }
  if (host && group('disk', 'Este equipo')) {
    const walk = (r, depth) => { const open = opened.has(r.path), f = { k: 'disk', v: r.path }; node(r.name, f, { depth, open, tip: r.path, go: () => { if (open && same(f, folder)) { opened.delete(r.path); renderTree(); } else openDisk(r.path); }, del: r.own && ['Quitar de la lista; no borra nada del disco', async () => { roots = await ask(host.diskRemove(r.path)); dropPins((f) => f.k === 'disk' && (f.v === r.path || f.v.startsWith(`${r.path}/`) || f.v.startsWith(`${r.path}\\`)) && !roots.some((x) => f.v.startsWith(x.path))); openFolder({ k: 'all' }); }] }); if (open && depth < 12) (kids.get(r.path) || []).forEach((d) => walk(d, depth + 1)); };
    roots.forEach((r) => walk(r, 0)); out.push(make('button', { className: 'tadd', textContent: 'Añadir carpeta', onclick: async () => { try { const r = await ask(host.diskAdd()); if (r) { roots = r; renderTree(); } } catch (e) { status(e.message); } } }));
  }
  if (group('net', 'En línea')) for (const [id, name] of SITES) { const b = node(name, { k: 'site', v: id }, { go: () => openSite(id) }); b.disabled = !host; if (!host) b.title = 'Necesita la app de escritorio'; }
  const top = $('#tree').scrollTop; $('#tree').replaceChildren(...out); $('#tree').scrollTop = top; if (hadFocus) $$('#tree [data-key]').find((b) => b.dataset.key === hadFocus)?.focus({ preventScroll: true });
}
const folderName = () => nameOf(folder);
function paintBar(n) {
  const q = $('#search').value.trim(); $('#savesearch').hidden = !q || smart.includes(q) || folder.k === 'disk'; $('#fimport').hidden = folder.k !== 'disk' || !n; $('#count').textContent = `${folderName()}: ${n} ${n === 1 ? 'pista' : 'pistas'}`;
}
// Para el teclado: recorre las carpetas visibles del árbol.
function stepFolder(by) { const l = $$('#tree .tn').filter((b) => !b.disabled && !/^(site|pin):/.test(b.dataset.key)), i = l.findIndex((b) => b.classList.contains('on')); l[clamp(i + by, 0, l.length - 1)]?.click(); }
const backFolder = () => { const f = lastFolder; f.k === 'disk' ? openDisk(f.v) : openFolder(f); };

// ---------- Plataformas ----------
const siteName = (s) => SITES.find(([k]) => k === s)?.[1] || s;
// Lo descargado para medir se guarda un rato, para no bajarlo otra vez al añadirlo.
const fetched = new Map();
function getOnline(s, t) {
  const k = `${s}|${t.id || t.url}|${t.file || ''}`; if (!fetched.has(k)) { const r = ask(host.catFetch(s, t.id, t.file || '')); r.catch(() => fetched.delete(k)); fetched.set(k, r); if (fetched.size > 12) fetched.delete(fetched.keys().next().value); }
  return fetched.get(k);
}
async function measure(blob) { const x = await rust(blob, 'scan'); if (x?.info) return x.info; const { L, R } = await decode(blob), r = await Engine.jobLater({ L, R, sr, analyze: true }); return { bpm: r.bpm, first: r.first, key: r.key, dur: r.dur, wave: r.wave }; }
async function addCat(s, t, b) {
  b.disabled = true; b.textContent = 'Descargando…'; const list = siteName(s);
  try { const r = await getOnline(s, t), license = r.license || 'CC BY', a = await importFiles([fileOf(r)], { list, meta: { title: r.title, artist: r.artist, source: r.url, license } }); if (!a.length) throw new Error('no se pudo leer el audio'); b.textContent = 'Añadida'; ynote(`${r.title} está en tu biblioteca. Atribución: ${r.artist}, ${license}, ${r.url}`); }
  catch (e) { b.disabled = false; b.textContent = 'Añadir'; ynote(`No se añadió: ${e.message}`); }
}
function catRow(s, t) {
  const cell = (x, c = '') => make('td', { textContent: x || '', className: c }), tr = make('tr'), title = cell(t.title), key = cell(''), dur = cell(t.dur ? fmt(t.dur) : ''), bpm = make('td'), end = make('td'), b = make('button'); title.title = t.title || ''; end.append(b);
  if (t.album) {
    b.textContent = 'Ver pistas'; key.textContent = ''; dur.textContent = 'Disco';
    b.onclick = async () => { b.disabled = true; try { const l = await ask(host.catAlbum(s, t.id)); tr.after(...l.map((x) => { const r = catRow(s, x); r.classList.add('sub-row'); return r; })); b.textContent = l.length ? 'Abierto' : 'Sin pistas'; } catch (e) { b.disabled = false; ynote(`No se pudo abrir el disco: ${e.message}`); } };
  } else {
    b.textContent = 'Añadir'; b.onclick = () => addCat(s, t, b);
    if (t.bpm) bpm.textContent = t.bpm.toFixed(1); else {
      const m = make('button', { className: 'mbpm', textContent: 'Medir', title: 'Descarga la pista y calcula su BPM y su tono' }); bpm.append(m);
      m.onclick = async () => { m.disabled = true; m.textContent = '…'; try { const r = await measure(fileOf(await getOnline(s, t))); bpm.textContent = r.bpm ? r.bpm.toFixed(1) : '–'; key.textContent = r.key || ''; dur.textContent = fmt(r.dur); } catch (e) { m.disabled = false; m.textContent = 'Medir'; ynote(`No se pudo medir: ${e.message}`); } };
    }
  }
  tr.append(title, cell(t.artist), bpm, key, dur, cell(siteName(s)), cell(t.license || 'CC BY'), end); return tr;
}
let searchNo = 0;
async function searchSites(q) {
  const pick = $('#ysite').value, sites = pick === 'all' ? SITES.slice(1).filter(([k]) => k !== 'youtube').map(([k]) => k) : [pick], no = ++searchNo; let left = sites.length, found = 0; const bad = []; $('#yres').replaceChildren(); $('#ytable').hidden = true; ynote('Buscando…');
  await Promise.all(sites.map(async (s) => {
    let l = [], err = ''; try { l = await ask(host.catSearch(s, q)); } catch (e) { err = e.message; }
    if (no !== searchNo) return; left--; found += l.length; if (err) bad.push(`${siteName(s)}: ${err}`); $('#yres').append(...l.map((t) => catRow(s, t))); $('#ytable').hidden = !$('#yres').children.length;
    ynote([left ? 'Buscando…' : found ? `${found} resultados` : 'Sin resultados con licencia libre', ...bad].join('. '));
  }));
}

// ---------- YouTube: búsqueda de metadatos y correspondencias locales ----------
const YOUTUBE_ID = /^[A-Za-z0-9_-]{11}$/;
const ytNote = (message) => { $('#yt-note').textContent = message; };
const ytBin = () => $('#ybin').value.trim() || 'yt-dlp';
let youtubeRows = [], youtubeSearch = 0, pendingYoutubeLink = null, youtubeLinkBusy = false;
let youtubeQuery = '', youtubeOffset = 0, youtubeHasMore = false, youtubeLoadingMore = false;
function youtubeRefId(value) {
  if (!value) return null;
  try {
    const url = new URL(value), host = url.hostname.replace(/^(www|m|music)\./, '');
    if (!['https:', 'http:'].includes(url.protocol)) return null;
    const id = host === 'youtu.be' ? url.pathname.split('/')[1] : host === 'youtube.com'
      ? url.searchParams.get('v') || url.pathname.match(/^\/(?:shorts|live|embed)\/([A-Za-z0-9_-]+)\/?$/)?.[1] : null;
    return YOUTUBE_ID.test(id || '') ? id : null;
  } catch { return null; }
}
const youtubeLocal = (id) => tracks.find((t) => !t.demo && (t.youtubeIds?.includes(id) || youtubeRefId(t.source) === id));
function openYoutubePane(query) {
  showTab('youtube'); const field = $('#yt-query');
  if (query) field.value = query;
  field.focus();
}
function paintYoutubeResults() {
  const cell = (text) => make('td', { textContent: text || '' });
  const localById = new Map();
  if (youtubeRows.length) for (const t of tracks) {
    if (t.demo) continue;
    for (const id of [...(t.youtubeIds || []), youtubeRefId(t.source)]) {
      if (id && !localById.has(id)) localById.set(id, t);
    }
  }
  $('#yt-rows').replaceChildren(...youtubeRows.map((result) => {
    const local = localById.get(result.id), tr = make('tr', { draggable: true });
    const title = cell(result.title), action = make('td');
    title.title = result.title;
    tr.ondragstart = (e) => {
      e.dataTransfer.effectAllowed = 'copyMove';
      if (local) e.dataTransfer.setData('text/hz404', local.id);
      else e.dataTransfer.setData('application/x-404hz-youtube', result.id);
    };
    if (local) {
      for (const n of ['A', 'B']) action.append(make('button', { type: 'button', textContent: n,
        className: n === 'A' ? 'la' : 'lb', title: `Cargar en el plato ${n}`, onclick: () => openYoutubeResult(result.id, decks[n]) }));
      tr.onclick = () => selectTrack(local.id);
    } else action.append(make('button', { type: 'button', textContent: 'Vincular archivo', disabled: youtubeLinkBusy,
      onclick: () => openYoutubeResult(result.id) }));
    tr.append(title, cell(result.artist), cell(result.dur > 0 ? fmt(result.dur) : ''), action);
    return tr;
  }));
  $('#yt-results').hidden = youtubeRows.length === 0;
  const more = $('#yt-more');
  if (more) {
    more.hidden = youtubeRows.length === 0 || (!youtubeHasMore && !youtubeLoadingMore);
    more.disabled = youtubeLoadingMore;
    more.textContent = youtubeLoadingMore ? 'Cargando más resultados…' : 'Cargar más resultados';
  }
}
async function searchYoutube(query) {
  query = query.trim();
  if (!query) return;
  const request = ++youtubeSearch, id = youtubeRefId(query), local = id && youtubeLocal(id);
  youtubeQuery = query; youtubeOffset = 0; youtubeHasMore = false; youtubeLoadingMore = false;
  youtubeRows = id ? [{ id, title: local?.title || 'Vídeo de YouTube', artist: local?.artist, dur: local?.dur }] : [];
  paintYoutubeResults();
  if (local) return ytNote('Audio vinculado. Arrastra la pista a un plato.');
  if (!host) return ytNote(id ? 'Vincula un archivo de tu equipo.' : 'Para buscar por título, abre la app de escritorio.');
  ytNote('Buscando…');
  try {
    const rows = await ask(host.ytSearch(ytBin(), query));
    if (request !== youtubeSearch) return;
    if (rows.length || !id) {
      youtubeRows = rows; youtubeOffset = rows.length; youtubeHasMore = !id && rows.length >= 50;
    }
    paintYoutubeResults();
    ytNote(youtubeRows.length ? 'Arrastra a un plato. Si hace falta, elige el archivo de audio.' : 'No encontré resultados.');
  } catch (e) {
    if (request === youtubeSearch) ytNote(id ? 'Puedes vincular un archivo aunque falten los datos del vídeo.' : e.message);
  }
}
async function moreYoutube() {
  if (!host || youtubeLoadingMore || !youtubeHasMore) return;
  const request = youtubeSearch, query = youtubeQuery;
  youtubeLoadingMore = true; paintYoutubeResults();
  try {
    const rows = await ask(host.ytSearch(ytBin(), query, youtubeOffset));
    if (request !== youtubeSearch) return;
    const seen = new Set(youtubeRows.map((r) => r.id));
    for (const row of rows) if (!seen.has(row.id)) { seen.add(row.id); youtubeRows.push(row); }
    youtubeOffset += rows.length;
    youtubeHasMore = rows.length >= 50;
    youtubeLoadingMore = false;
    paintYoutubeResults();
    if (rows.length) ytNote('Arrastra a un plato. Si hace falta, elige el archivo de audio.');
  } catch (e) {
    if (request !== youtubeSearch) return;
    youtubeLoadingMore = false; paintYoutubeResults(); ytNote(e.message);
  }
}
async function loadYoutubeTrack(d, t) {
  if (await put(d, t)) ytNote(`${t.title} cargada en ${d.name}.`);
  else ytNote(`No se pudo cargar ${t.title} en ${d.name}.`);
}
function openYoutubeResult(id, d) {
  const result = youtubeRows.find((t) => t.id === id);
  if (!result) return;
  const local = youtubeLocal(id);
  if (local) return d && loadYoutubeTrack(d, local);
  if (youtubeLinkBusy) return ytNote('Espera a que termine la vinculación en curso.');
  const target = d && activeDeck(d.name);
  pendingYoutubeLink = { id, deck: d, target, token: target?.token, session: sandbox };
  $('#yt-file').click();
}
async function linkYoutubeFile(file, request) {
  youtubeLinkBusy = true; paintYoutubeResults(); ytNote('Vinculando el archivo de audio…');
  try {
    const [t] = await importFiles([file], { list: 'YouTube' });
    if (!t) throw new Error('No se pudo leer el archivo de audio.');
    const youtubeIds = [...new Set([...(t.youtubeIds || []), request.id])];
    await Library.save({ ...t, youtubeIds }); t.youtubeIds = youtubeIds;
    if (request.deck && request.session === sandbox && activeDeck(request.deck.name) === request.target && request.token === request.target.token) {
      await loadYoutubeTrack(request.deck, t);
    } else ytNote(`${t.title} vinculada. Puedes arrastrarla a un plato.`);
  } catch (e) { ytNote(e.message); }
  finally { youtubeLinkBusy = false; paintYoutubeResults(); }
}
function initYoutube() {
  $('#yt-search').onsubmit = (e) => { e.preventDefault(); searchYoutube($('#yt-query').value); };
  $('#yt-more').onclick = () => moreYoutube();
  $('#yt-results').addEventListener('scroll', () => {
    const results = $('#yt-results');
    if (results.scrollTop + results.clientHeight >= results.scrollHeight - 120) moreYoutube();
  }, { passive: true });
  const file = $('#yt-file');
  file.onchange = (e) => {
    const request = pendingYoutubeLink, audio = e.target.files[0];
    pendingYoutubeLink = null; file.value = '';
    if (audio && request) linkYoutubeFile(audio, request);
  };
  file.oncancel = () => { pendingYoutubeLink = null; };
  const input = $('#ybin'); input.value = localStorage.getItem('hz404.ytdlp') || 'yt-dlp';
  input.disabled = !host;
  input.onchange = async () => {
    const bin = ytBin(); localStorage.setItem('hz404.ytdlp', bin);
    try { const version = await ask(host.ytVersion(bin)); if (ytBin() === bin) $('#yt-version').textContent = `yt-dlp ${version}`; }
    catch (e) { if (ytBin() === bin) $('#yt-version').textContent = e.message; }
  };
}

// ---------- Cola de Automix (la cola y la mezcla están en app.js) ----------
async function queueTracks(list) { let n = 0, last; for (const t of list) { const r = t && await fromDisk(t); if (r) { putSideTrack('queue', r.id); n++; last = r; } } if (n) status(n === 1 ? `${last.title} está en la cola de Automix` : `${n} pistas en la cola de Automix`); }
function queueSort() { // encadena cada pista con la más cercana en tempo y tono
  const l = sideTracks('queue'), out = []; let cur = D.find((d) => d.playing)?.track || l[0];
  while (l.length) { const cost = (t) => tempoGap(t.bpm, cur?.bpm) * 10 + (keysMatch(t.key, cur?.key) ? 0 : 0.4); let best = l[0]; for (const t of l) if (cost(t) < cost(best)) best = t; l.splice(l.indexOf(best), 1); out.push(best.id); cur = best; } sideLists.queue = out; saveSideLists();
}
function queueShuffle() { const q = sideLists.queue; for (let i = q.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [q[i], q[j]] = [q[j], q[i]]; } saveSideLists(); }

// ---------- Vistas ----------
const VIEWS = { pro: ['Pro', [], 'm'], essential: ['Esencial', ['grid', 'cues2'], 's'], library: ['Biblioteca', ['grid', 'cues2', 'jog', 'fx'], 's'], video: ['Vídeo', ['grid', 'cues2', 'tree'], 's'] };
const PARTS = [['waves', 'Ondas'], ['jog', 'Platos giratorios'], ['cues2', 'Hot cues 5 a 8'], ['grid', 'Salto y rejilla'], ['fx', 'Efectos de los platos'], ['tree', 'Carpetas'], ['side', 'Panel lateral']];
const view = { name: localStorage.getItem('hz404.layout') || 'pro', set: {}, ...readSaved('hz404.view', {}) }; if (!VIEWS[view.name]) view.name = 'pro';
const viewSet = () => (view.set[view.name] ||= { off: [...VIEWS[view.name][1]], wave: VIEWS[view.name][2] });
function paintView() {
  const s = viewSet(); document.body.dataset.layout = view.name; document.body.dataset.hide = s.off.join(' '); document.body.dataset.wave = s.wave; $('#layout').textContent = VIEWS[view.name][0]; keep('hz404.view', view);
  $('#lviews').replaceChildren(...Object.entries(VIEWS).map(([k, [t]]) => { const b = make('button', { textContent: t, onclick: () => { view.name = k; paintView(); if (k === 'video' && !$('[data-mix=video]').disabled) mixTab('video'); else if (k !== 'video') mixTab('audio'); } }); b.classList.toggle('on', k === view.name); return b; }));
  $('#lparts').replaceChildren(...PARTS.map(([k, t]) => make('label', {}, t, make('input', { type: 'checkbox', checked: !s.off.includes(k), onchange: (e) => { s.off = e.target.checked ? s.off.filter((x) => x !== k) : [...s.off, k]; paintView(); $$('#lparts input')[PARTS.findIndex(([x]) => x === k)].focus(); } })))); $('#lwave').value = s.wave;
}

function initBrowser() {
  $('#yall').onclick = async () => { for (const m of $$('#yres .mbpm')) if (m.isConnected && !m.disabled) await m.onclick(); };
  $('#search').oninput = renderRows; $('#savesearch').onclick = () => { const q = $('#search').value.trim(); smart.push(q); keep('hz404.smart', smart); shut.delete('smart'); openFolder({ k: 'smart', v: q }); status('Carpeta de búsqueda guardada'); };
  $('#fimport').onclick = async (e) => { const b = e.target, name = folderName(), l = [...diskTracks]; b.disabled = true; for (const [i, t] of l.entries()) { b.textContent = `${i + 1} de ${l.length}`; const r = await fromDisk(t); if (r && !r.lists?.includes(name)) { (r.lists ||= []).push(name); saveTrack(r); } } b.disabled = false; b.textContent = 'Importar carpeta'; renderRows(); status(`${name} es ahora una lista`); };
  if (host) { refreshRoots(); $('#addDir').hidden = true; } options($('#ysite'), SITES.filter(([id]) => id !== 'youtube'), 'all'); initYoutube();
  $('#qall').onclick = () => queueTracks(visible().filter((t) => !t.disk || tracks.some((x) => x.id === t.id))); $('#qsort').onclick = queueSort; $('#qshuffle').onclick = queueShuffle; $('#qclear').onclick = () => { sideLists.queue = []; saveSideLists(); };
  showSideview('pads');
  const popup = (b, m, right) => { b.onclick = () => { const r = b.getBoundingClientRect(); m.style.top = `${r.bottom + 6}px`; if (right) m.style.right = `${innerWidth - r.right}px`; else m.style.left = `${r.left}px`; m.togglePopover(); }; m.addEventListener('toggle', (e) => b.setAttribute('aria-expanded', e.newState === 'open')); };
  popup($('#layout'), $('#lmenu')); popup($('#menu'), $('#tmenu'), true); $$('#tmenu button').forEach((b) => b.addEventListener('click', () => { if (b.dataset.btn !== 'quant') $('#tmenu').hidePopover(); }));
  // El menú se señala solo si hay algo en marcha dentro.
  const mark = () => $('#menu').classList.toggle('on', !!$('#tmenu .on:not([data-btn=quant])')); $$('#tmenu button').forEach((b) => new MutationObserver(mark).observe(b, { attributes: true, attributeFilter: ['class'] }));
  $('#cown').oninput = (e) => tinting && setTint(tinting, e.target.value);
  const paintColors = () => { const c = shownColors(); $$('[data-col]').forEach((i) => { i.value = c[i.dataset.col]; }); }; $('#lmenu').addEventListener('toggle', paintColors);
  $$('[data-col]').forEach((i) => { i.oninput = () => setColor(i.dataset.col, i.value); i.onchange = paintColors; }); $('#theme-reset').onclick = () => { useTheme(theme); paintColors(); };
  // Con el buscador abierto, un clic en los platos, el mezclador o la lista no le quita el foco: se puede seguir escribiendo.
  // Cargar una pista o pulsar Reproducir sí sale del buscador, igual que Esc.
  document.addEventListener('change', (e) => { if (!byKey && e.target.matches('select,input[type=range],input[type=checkbox]') && !e.target.closest('dialog')) e.target.blur(); });
  // Con los demás campos (tu nombre, YouTube, menús…), un clic fuera devuelve el teclado a los platos.
  document.addEventListener('pointerdown', (e) => { const f = document.activeElement; if (f !== $('#search') && f?.matches('input,select,textarea') && !f.closest('dialog') && f !== e.target && !e.target.closest('label')?.contains(f)) f.blur(); }, true);
  document.addEventListener('mousedown', (e) => { if (document.activeElement === $('#search') && e.target.closest('.play')) $('#search').blur(); else if (document.activeElement === $('#search') && !e.target.closest('input,select,textarea,dialog,[draggable=true]')) e.preventDefault(); });
  options($('#ljog'), Object.entries(JOGS), jogStyle); $('#ljog').onchange = (e) => { jogStyle = e.target.value; localStorage.setItem('hz404.jog', jogStyle); }; $('#lwave').onchange = (e) => { viewSet().wave = e.target.value; paintView(); }; $('#lreset').onclick = () => { delete view.set[view.name]; paintView(); }; paintView();
  const dj = $('#dj'); dj.value = localStorage.getItem('hz404.dj') || ''; const title = () => { document.title = dj.value.trim() ? `404 Hz · ${dj.value.trim()}` : '404 Hz'; }; dj.onchange = () => { localStorage.setItem('hz404.dj', dj.value.trim()); title(); }; dj.onkeydown = (e) => { if (e.key === 'Enter') dj.blur(); }; title();
}
