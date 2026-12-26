// Configuración y teclado. Usa los mandos ya registrados en app.js (controls, decks, midiApi...).

// ---------- Acciones de teclado ----------
// Las que no son un botón de la pantalla. down al pulsar, up al soltar; repeat admite mantener la tecla.
let activeName = 'A';
function setActive(n) { activeName = n; for (const d of D) { d.el.classList.toggle('active', d.name === n); d.el.setAttribute('aria-current', d.name === n); } }
D.forEach((d) => d.el.addEventListener('pointerdown', () => setActive(d.name), true)); setActive('A');
const PAGES = ['Hot cues', 'Loops', 'Sampler'], padPage = { A: 0, B: 0 }, loopSize = { A: 4, B: 4 };
const ACTIONS = {};
const act = (id, name, down, up, repeat) => { ACTIONS[id] = { name, down, up, repeat }; };

function stepPitch(d, by) {
  if (!d.loaded) return;
  if (d.sync) { d.pitch = d.rate - 1; d.sync = false; }
  d.pitch = clamp(d.pitch + by, -d.range, d.range); paintDeck(d);
}
function resetPitch(d, secs = 1) { // vuelve al tempo original poco a poco; si alguien mueve el tempo, lo deja
  if (d.sync) { d.pitch = d.rate - 1; d.sync = false; }
  let last = d.pitch; const from = d.pitch, t0 = performance.now(), token = d.token, session = sandbox;
  const run = () => {
    if (sandbox !== session || d.pitch !== last || d.sync || d.token !== token) return; const q = Math.min(1, (performance.now() - t0) / (secs * 1000));
    d.pitch = last = from * (1 - q); paintDeck(d); if (q < 1) setTimeout(run, 30);
  };
  run();
}
function jumpBeats(k) { const d = decks[activeName]; if (d.loaded) d.seek(clamp(d.pos + k * d.beat, 0, d.n - 1)); }
function stopDeck(d) { // primera pulsación: para y vuelve al cue; las siguientes recorren los hot cues
  if (!d.loaded) return;
  if (d.playing) { d.play(false); d.seek(d.cue); } else {
    const c = (d.track.cues || []).filter((x) => x != null).sort((a, b) => a - b); if (!c.length) d.seek(d.cue);
    else { d.cue = c.find((x) => x > d.pos + 0.02 * sr) ?? c[0]; d.seek(d.cue); }
  }
  paintDeck(d);
}
function loopKey(n, how) {
  const d = decks[n]; if (!d.loaded) return;
  if (how === 'on') d.setLoop(d.loop ? null : loopSize[n], quant);
  else { loopSize[n] = clamp((d.loop?.beats || loopSize[n]) * (how === 'half' ? 0.5 : 2), 0.125, 64); if (d.loop) d.setLoop(loopSize[n]); status(`Loop ${n}: ${loopSize[n]} ${loopSize[n] === 1 ? 'pulso' : 'pulsos'}`); }
  paintDeck(d);
}
function bendKey(n, k, on) {
  const d = decks[n]; if (!on) { d.hold = 0; return; }
  if (d.playing) d.hold = 0.04 * k; else if (d.loaded) d.seek(d.pos + k * d.beat / 4);
}
const padTarget = (n, i) => [`${n}.hc${i}`, i < 7 ? `${n}.loop${LOOPS[i - 1]}` : null, `pad${i}`][padPage[n]];
function padKey(n, i) {
  if (padPage[n] === 1 && i > 6) return loopKey(n, i === 7 ? 'half' : 'double');
  controls[padTarget(n, i)]?.down();
}
let mixing = 0;
function mixNow() {
  const live = D.filter((d) => d.playing), from = live.length === 2 ? (xf.v > 0.5 ? decks.B : decks.A) : live[0]; if (!from) return status('No hay nada sonando que mezclar');
  const to = other(from); if (!to.loaded) return status('Carga antes una pista en el otro plato');
  if (!to.playing) {
    const r = from.bpm / (to.track.bpm || 1), near = [r, r / 2, r * 2].some((x) => Math.abs(x - 1) < 0.1);
    if (near) { if (from.sync) { from.pitch = from.rate - 1; from.sync = false; } to.sync = true; to.follow(from); } to.play(true);
  }
  clearInterval(mixing); const a = xf.v, b = to === decks.B ? 1 : 0, t0 = ctx.currentTime, tokens = [from.token, to.token], session = sandbox;
  mixing = setInterval(() => {
    if (session !== sandbox || from.token !== tokens[0] || to.token !== tokens[1]) return clearInterval(mixing); const q = Math.min(1, (ctx.currentTime - t0) / 8); xf.set(a + (b - a) * q);
    if (q === 1) { clearInterval(mixing); if (to.sync) { to.pitch = to.rate - 1; to.sync = false; } from.play(false); D.forEach(paintDeck); }
  }, 30);
  D.forEach(paintDeck); status(`Mezclando hacia el plato ${to.name}`);
}

for (const n of ['A', 'B']) {
  const d = () => decks[n], P = `Plato ${n}: `;
  act(`${n}!stop`, `${P}parar y recorrer cues`, () => stopDeck(d()));
  act(`${n}!loop`, `${P}loop del tamaño elegido`, () => loopKey(n, 'on')); act(`${n}!half`, `${P}loop a la mitad`, () => loopKey(n, 'half')); act(`${n}!double`, `${P}loop al doble`, () => loopKey(n, 'double'));
  act(`${n}!slow`, `${P}frenar mientras se mantiene`, () => bendKey(n, -1, true), () => bendKey(n, -1, false)); act(`${n}!fast`, `${P}acelerar mientras se mantiene`, () => bendKey(n, 1, true), () => bendKey(n, 1, false));
  act(`${n}!down`, `${P}tempo −0,2 %`, () => stepPitch(d(), -0.002), null, true); act(`${n}!up`, `${P}tempo +0,2 %`, () => stepPitch(d(), 0.002), null, true); act(`${n}!reset`, `${P}tempo original`, () => resetPitch(d()));
  for (let i = 1; i <= 8; i++) act(`${n}!pad${i}`, `${P}pad ${i}`, () => padKey(n, i), () => { if (padPage[n] === 2) controls[`pad${i}`].up(); });
  act(`${n}!page`, `${P}cambiar página de pads`, () => { padPage[n] = (padPage[n] + 1) % PAGES.length; status(`Pads del plato ${n}: ${PAGES[padPage[n]]}`); });
  act(`${n}!load`, `${P}cargar la pista elegida`, () => midiApi.load(n));
  for (const [k, t] of [['play', 'reproducir o pausar'], ['cue', 'cue'], ['sync', 'sync'], ['fx', 'efecto'], ['pfl', 'oír en audífonos'], ['keylock', 'mantener tono'], ['loop4', 'loop de 4 pulsos'], ...[1, 2, 3, 4, 5, 6, 7, 8].map((i) => [`hc${i}`, `hot cue ${i}`])]) act(`${n}.${k}`, P + t, () => controls[`${n}.${k}`].down(), () => controls[`${n}.${k}`].up?.());
}
for (let i = 1; i <= 8; i++) act(`pad${i}`, `Sampler ${i}`, () => controls[`pad${i}`].down(), () => controls[`pad${i}`].up());
act('deck', 'Cambiar de plato activo', () => { document.activeElement?.blur?.(); setActive(activeName === 'A' ? 'B' : 'A'); status(`Plato ${activeName} activo`); });
act('!play', 'Plato activo: reproducir o pausar', () => controls[`${activeName}.play`].down()); act('!load', 'Plato activo: cargar la pista elegida', () => midiApi.load(activeName));
act('!back', 'Plato activo: un pulso atrás', () => jumpBeats(-1), null, true); act('!fwd', 'Plato activo: un pulso adelante', () => jumpBeats(1), null, true); act('!back4', 'Plato activo: cuatro pulsos atrás', () => jumpBeats(-4), null, true); act('!fwd4', 'Plato activo: cuatro pulsos adelante', () => jumpBeats(4), null, true);
act('xf-', 'Crossfader hacia A', () => xf.set(xf.v - 0.04), null, true); act('xf+', 'Crossfader hacia B', () => xf.set(xf.v + 0.04), null, true);
act('both+', 'Subir el tempo de los dos platos', () => D.forEach((d) => { if (!d.sync) stepPitch(d, 0.002); }), null, true); act('both-', 'Bajar el tempo de los dos platos', () => D.forEach((d) => { if (!d.sync) stepPitch(d, -0.002); }), null, true);
act('mix', 'Mezclar ahora hacia el otro plato', mixNow);
act('pfl', 'Pasar la preescucha al otro plato', () => { const on = (n) => midiApi.deck(n).pfl, to = on('A') && !on('B') ? 'B' : 'A'; for (const n of ['A', 'B']) if (on(n) !== (n === to)) controls[`${n}.pfl`].down(); status(`Preescucha en el plato ${to}`); });
act('list-', 'Carpeta anterior', () => { showTab('music'); stepFolder(-1); }, null, true); act('list+', 'Carpeta siguiente', () => { showTab('music'); stepFolder(1); }, null, true);
act('listBack', 'Volver a la última carpeta', () => backFolder());
act('row-', 'Pista anterior', () => midiApi.browse(-1), null, true); act('row+', 'Pista siguiente', () => midiApi.browse(1), null, true);
act('focus', 'Alternar entre carpetas, búsqueda y pistas', () => { showTab('music'); const s = $('#search'), a = document.activeElement; if (a === s) s.blur(); else if (a?.closest?.('#tree') || !$('#tree').offsetWidth) s.focus(); else ($('#tree .tn.on') || $('#tree .tn'))?.focus(); });
act('tab', 'Cambiar el panel de preparación', () => {
  const tabs = $$('[data-side]'), index = tabs.findIndex((b) => b.getAttribute('aria-selected') === 'true');
  showSideview(tabs[(index + 1) % tabs.length].dataset.side);
});
act('agenda', 'Abrir agenda', () => openAgenda());
act('keys', 'Ver todas las teclas', () => openSettings('keys'));
act('settings', 'Abrir configuración', () => openSettings());

// ---------- Mapas ----------
const both = (keys, ids) => keys.split(' ').flatMap((k, i) => k.split('/').map((c, j) => [c, ids[i].replace('?', 'AB'[j])]));
const CODE = { '-': 'Minus', '=': 'Equal', '[': 'BracketLeft', ']': 'BracketRight', ';': 'Semicolon', "'": 'Quote', ',': 'Comma', '.': 'Period', '|': 'Slash', '`': 'Backquote' };
const code = (c) => CODE[c] || (/^\d$/.test(c) ? `Digit${c}` : /^[A-Z]$/.test(c) ? `Key${c}` : c);
const keymap = (pre, list) => Object.fromEntries(list.map(([k, id]) => [pre + code(k), id]));
const MAPS = {
  // Mismas combinaciones que el teclado por defecto de VirtualDJ; "|" representa la tecla "/".
  vdj: { name: 'Compatible con VirtualDJ', search: true, keys: {
    ...keymap('Alt+', both("1/7 2/8 3/9 4/0 5/- 6/= Q/U W/I E/O R/P T/[ Y/] A/J S/K D/L F/; Z/M X/, C/. V/| G/'", ['?.play', '?.cue', '?!stop', '?!loop', '?!half', '?!double', '?.sync', '?!slow', '?!fast', '?!down', '?!up', '?!reset', ...[1, 2, 3, 4, 5, 6, 7, 8].map((i) => `?!pad${i}`), '?!page'])),
    'Alt+Backquote': 'pfl', 'Alt+Backspace': 'mix', 'Alt+ArrowLeft': 'xf-', 'Alt+ArrowRight': 'xf+', 'Alt+ArrowUp': 'both+', 'Alt+ArrowDown': 'both-',
    'Ctrl+ArrowLeft': 'A!load', 'Ctrl+ArrowRight': 'B!load', 'Ctrl+ArrowUp': 'list-', 'Ctrl+ArrowDown': 'list+', 'Ctrl+Backspace': 'listBack', 'Ctrl+Tab': 'tab', Tab: 'deck', 'Shift+Tab': 'focus', Space: '!play', Enter: '!load', ArrowLeft: '!back', ArrowRight: '!fwd', 'Shift+ArrowLeft': '!back4', 'Shift+ArrowRight': '!fwd4', ArrowUp: 'row-', ArrowDown: 'row+', 'Shift+Escape': 'settings', F1: 'keys' } },
  simple: { name: 'Teclas sueltas de 404 Hz', keys: {
    ...keymap('', both('Q/P W/O E/I R/U T/Y 1/7 2/8 3/9 4/0', ['?.play', '?.cue', '?.sync', '?.loop4', '?.fx', '?.hc1', '?.hc2', '?.hc3', '?.hc4'])), ...keymap('', [...'ZXCVBNM,'].map((c, i) => [c, `pad${i + 1}`])),
    ArrowLeft: 'xf-', ArrowRight: 'xf+', 'Shift+ArrowLeft': 'A!load', 'Shift+ArrowRight': 'B!load', ArrowUp: 'row-', ArrowDown: 'row+', Tab: 'deck', 'Shift+Tab': 'focus', Space: '!play', Enter: '!load', 'Shift+Escape': 'settings', F1: 'keys' } },
};
let kb = { map: 'vdj', own: {} }; try { kb = { ...kb, ...JSON.parse(localStorage.getItem('hz404.keys') || '{}') }; } catch { /* ajuste dañado: se usa el normal */ }
if (!MAPS[kb.map]) kb.map = 'vdj';
const saveKeys = () => localStorage.setItem('hz404.keys', JSON.stringify(kb));
const ownKeys = () => (kb.own[kb.map] ||= {}); // cambios del usuario: combinación → acción, o null si la quitó
const activeKeys = () => ({ ...MAPS[kb.map].keys, ...ownKeys() });
const isMac = /Mac/.test(navigator.userAgent);
const combo = (e) => `${e.ctrlKey || e.metaKey ? 'Ctrl+' : ''}${e.altKey ? 'Alt+' : ''}${e.shiftKey ? 'Shift+' : ''}${e.code}`;
const GLYPH = { Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/', Backquote: '`', ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Backspace: 'Retroceso', Escape: 'Esc', Tab: 'Tab', Space: 'Espacio' };
const nice = (k) => k.split('+').map((p) => ({ Ctrl: isMac ? 'Cmd' : 'Ctrl', Alt: isMac ? 'Opción' : 'Alt', Shift: 'Mayús' })[p] || GLYPH[p] || p.replace(/^(Key|Digit)/, '')).join(' + ');

const downKeys = new Map(); let learnKey = null;
// Un botón o menú solo se queda con el teclado si se llegó a él con el teclado; con el ratón, las teclas siguen siendo de los platos.
let byKey = false, lastPointer = -1e9;
addEventListener('pointerdown', () => { lastPointer = performance.now(); byKey = false; }, true); addEventListener('focusin', () => { if (performance.now() - lastPointer > 400) byKey = true; }, true);
const releaseKeys = () => { downKeys.forEach((id) => ACTIONS[id]?.up?.()); downKeys.clear(); };
addEventListener('keydown', (e) => {
  if (learnKey) return captureKey(e);
  if ($('dialog[open]')) return;
  const inField = (e.target.matches?.('input:not([type=range]):not([type=checkbox]):not([type=color]),select:open,textarea') || (byKey && e.target.matches?.('select'))), id = activeKeys()[combo(e)], mod = e.ctrlKey || e.metaKey || e.altKey;
  // En un campo de texto solo pasan los atajos con Alt o Ctrl que no sirven para editar.
  if (inField && !(id && ((e.altKey && !e.ctrlKey) || ['Tab', 'Shift+Tab', 'Ctrl+Tab', 'Shift+Escape', 'Ctrl+ArrowUp', 'Ctrl+ArrowDown'].includes(combo(e))))) {
    if (e.target.id === 'search' && ['Enter', 'ArrowDown', 'ArrowUp', 'Escape'].includes(e.key)) { e.preventDefault(); e.target.blur(); if (e.key !== 'Escape' && !visible().some((t) => t.id === sel)) midiApi.browse(1); }
    else if (e.key === 'Escape') e.target.blur();
    return;
  }
  if (['Enter', 'Space'].includes(e.code) && byKey && e.target.matches?.('button,input,summary,[role=slider]')) return; // botón elegido con el teclado
  if (id && ACTIONS[id]) { e.preventDefault(); ctx.resume(); const a = ACTIONS[id]; if (e.repeat && !a.repeat) return; if (a.up) downKeys.set(e.code, id); a.down(); return; }
  // Con el mapa compatible, escribir busca directamente.
  if (MAPS[kb.map].search && !mod && !inField && e.key.length === 1 && e.key !== ' ') { showTab('music'); const s = $('#search'); s.value = ''; s.focus(); }
});
// Se atiende al soltar la tecla aunque Alt se haya soltado antes.
addEventListener('keyup', (e) => { const id = downKeys.get(e.code); if (id) { downKeys.delete(e.code); ACTIONS[id].up(); } if (e.key === 'Alt') e.preventDefault(); });
addEventListener('blur', releaseKeys);

// ---------- Ventana de configuración ----------
function setTab(n) { $$('[data-set]').forEach((b) => b.classList.toggle('on', b.dataset.set === n)); $$('[data-setp]').forEach((p) => { p.hidden = p.dataset.setp !== n; }); learnKey = null; paintKeys(); }
function openSettings(tab) { releaseKeys(); paintGeneral(); setTab(tab || $('[data-set].on')?.dataset.set || 'general'); if (!$('#settings').open) $('#settings').showModal(); }
function paintGeneral() {
  options($('#set-theme'), Store.installed('theme').map((t) => [t.id, t.name]), localStorage.getItem('hz404.theme')); options($('#set-pack'), samplePacks().map((p) => [p.id, p.name]), localStorage.getItem('hz404.pack') || 's.base'); $('#set-pack').disabled = !!sandbox;
  $('#set-quant').checked = quant; for (const d of D) { $(`#set-lock${d.name}`).checked = d.keylock; $(`#set-range${d.name}`).value = String(d.range); } $('#set-start').value = localStorage.getItem('hz404.start') || 'live';
}
$('#set-theme').onchange = (e) => useTheme(Store.get(e.target.value)); $('#set-pack').onchange = (e) => usePack(packById(e.target.value));
$('#set-quant').onchange = () => $('[data-btn=quant]').click(); $('#set-start').onchange = (e) => localStorage.setItem('hz404.start', e.target.value);
for (const n of ['A', 'B']) {
  $(`#set-lock${n}`).onchange = (e) => { decks[n].setKeylock(e.target.checked); paintDeck(decks[n]); };
  $(`#set-range${n}`).onchange = (e) => { const d = decks[n]; d.range = +e.target.value; d.pitch = clamp(d.pitch, -d.range, d.range); paintDeck(d); };
}
$$('[data-set]').forEach((b) => { b.onclick = () => setTab(b.dataset.set); });
for (const [id, name] of [['set-audio', 'audio'], ['set-midi', 'midi'], ['set-phone', 'phone']]) $(`#${id}`).onclick = () => { $('#settings').close(); $(`[data-btn=${name}]`).click(); };
$('#set-src').onclick = () => { $('#settings').close(); showTab('src'); };
$('#settings').addEventListener('close', () => { learnKey = null; });

const kmsg = (t) => { $('#kmsg').textContent = t; };
function paintKeys() {
  options($('#kmap'), Object.entries(MAPS).map(([k, m]) => [k, m.name]), kb.map); const map = activeKeys(), q = $('#kfind').value.trim().toLowerCase();
  $('#krows').replaceChildren(...Object.entries(ACTIONS).filter(([, a]) => !q || a.name.toLowerCase().includes(q)).map(([id, a]) => {
    const tr = document.createElement('tr'), t = document.createElement('td'), k = document.createElement('td'), c = document.createElement('td'), b = document.createElement('button'), keys = Object.keys(map).filter((x) => map[x] === id);
    t.textContent = a.name; k.textContent = keys.map(nice).join('  ·  ') || 'Sin tecla'; k.classList.toggle('none', !keys.length); b.textContent = learnKey === id ? 'Pulsa una tecla…' : 'Cambiar'; b.classList.toggle('on', learnKey === id);
    b.onclick = () => { learnKey = learnKey === id ? null : id; b.blur(); kmsg(learnKey ? `Pulsa la combinación para "${a.name}". Esc cancela; Supr la deja sin tecla.` : ''); paintKeys(); }; c.append(b); tr.append(t, k, c); return tr;
  }));
}
function captureKey(e) {
  e.preventDefault(); e.stopPropagation(); if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key) || e.repeat) return;
  const id = learnKey, k = combo(e), map = activeKeys(), own = ownKeys(); learnKey = null;
  if (k === 'Escape') kmsg('');
  else {
    for (const x of Object.keys(map)) if (map[x] === id) own[x] = null;
    if (k === 'Delete') kmsg(`"${ACTIONS[id].name}" queda sin tecla`);
    else { const was = map[k] && map[k] !== id ? ACTIONS[map[k]]?.name : ''; own[k] = id; kmsg(`${nice(k)} → ${ACTIONS[id].name}${was ? `. Antes era "${was}"` : ''}`); }
    for (const x of Object.keys(own)) if ((MAPS[kb.map].keys[x] ?? null) === own[x]) delete own[x]; saveKeys();
  }
  paintKeys();
}
// Esc cierra los diálogos: mientras se aprende una tecla no debe hacerlo.
$('#settings').addEventListener('cancel', (e) => { if (learnKey) e.preventDefault(); });
$('#kmap').onchange = (e) => { kb.map = e.target.value; saveKeys(); kmsg(''); paintKeys(); }; $('#kfind').oninput = paintKeys;
$('#kreset').onclick = () => { kb.own[kb.map] = {}; saveKeys(); kmsg('Teclas de este mapa restablecidas'); paintKeys(); };

// Copia de los ajustes (no incluye la música)
$('#set-export').onclick = () => {
  const data = Object.fromEntries(Object.keys(localStorage).filter((k) => k.startsWith('hz404.') && !['hz404.audio', 'hz404.banks', 'hz404.sideLists', 'hz404.scan', 'hz404.events'].includes(k)).map((k) => [k, localStorage.getItem(k)])), a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([JSON.stringify({ app: '404 Hz', data }, null, 1)], { type: 'application/json' })); a.download = '404hz-ajustes.json'; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 10000);
};
$('#set-import').onclick = () => $('#set-file').click();
$('#set-file').onchange = async (e) => {
  const f = e.target.files[0]; e.target.value = ''; if (!f) return; const note = $('#set-note');
  try {
    const { app, data } = JSON.parse(await f.text()); if (app !== '404 Hz' || !data) throw new Error('no es una copia de 404 Hz');
    if (Object.values(Engine.decks).some((d) => d.playing)) throw new Error('para la música primero, porque la app se recarga');
    for (const [k, v] of Object.entries(data)) if (/^hz404\.\w+$/.test(k) && typeof v === 'string') localStorage.setItem(k, v); location.reload();
  } catch (x) { note.textContent = `No se pudo importar: ${x.message}`; }
};
