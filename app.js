const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const { ctx, sr, HOP } = Engine;
let sandbox = null, enteringSandbox = false;
const activeDeck = (n) => (sandbox ? Engine.rehearsal : Engine.decks)[n];
const decks = Object.fromEntries(['A', 'B'].map((n) => [n, new Proxy({ el: null, vu: null, pf: null, lv: 0 }, {
  get(view, key) {
    if (Object.hasOwn(view, key)) return view[key];
    const deck = activeDeck(n), value = deck[key];
    return typeof value === 'function' ? value.bind(deck) : value;
  },
  set(view, key, value) { (Object.hasOwn(view, key) ? view : activeDeck(n))[key] = value; return true; },
})]));
const D = [decks.A, decks.B], other = (d) => (d === decks.A ? decks.B : decks.A);
const clamp = (x, a, b) => Math.max(a, Math.min(b, x)), fmt = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
const COL = { A: '#ff9577', B: '#8bd8bd' }, WELL = { c: '#111013', bg: '#171619', p: '#222125' }, CUES = ['#f0c95a', '#e87a9f', '#8fb8f0', '#a8d46f', '#c79bf0', '#f29a5b', '#6fd3d6', '#e6e0d8'];
const status = (t) => { $('#status').textContent = t; };
let quant = true, tracks = [], sel = null, sort = { k: 'title', d: 1 };

// ---------- Controles: cada uno se registra para ratón, teclado y MIDI ----------
const controls = {};
function control(el, id, { v = 0.5, axis = 'y', label, on }) {
  const c = { v, set(x, silent) { c.v = clamp(x, 0, 1); el.style.setProperty('--v', c.v); el.setAttribute('aria-valuenow', Math.round(c.v * 100)); if (!silent) on(c.v); } };
  controls[id] = c; el.dataset.id = id; el.tabIndex = 0;
  Object.entries({ role: 'slider', 'aria-label': label, 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-orientation': axis === 'x' ? 'horizontal' : 'vertical' }).forEach((a) => el.setAttribute(...a));
  el.onpointerdown = (e) => {
    if (learning) return;
    e.preventDefault(); if (document.activeElement !== $('#search')) el.focus({ preventScroll: true }); el.setPointerCapture(e.pointerId);
    const fader = el.classList.contains('fader'), span = fader ? (axis === 'x' ? el.clientWidth - 24 : el.clientHeight - 16) : 150;
    let last = axis === 'x' ? e.clientX : -e.clientY;
    el.onpointermove = (m) => { const p = axis === 'x' ? m.clientX : -m.clientY; c.set(c.v + (p - last) / span * (m.shiftKey ? 0.15 : 1)); last = p; };
    el.onpointerup = el.onpointercancel = () => { el.onpointermove = null; };
  };
  el.ondblclick = () => c.set(v);
  el.addEventListener('wheel', (e) => { e.preventDefault(); c.set(c.v - Math.sign(e.deltaY) * (e.shiftKey ? 0.005 : 0.03)); }, { passive: false });
  el.onkeydown = (e) => { if (!byKey) return; const s = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key]; if (s) { e.preventDefault(); e.stopPropagation(); c.set(c.v + s * 0.02); } };
  c.set(v); return c;
}
function knob(el, id, o) { el.classList.add('ctl'); el.innerHTML = '<div class="dial"></div><span></span>'; $('span', el).textContent = o.label.split('·')[0].trim(); return control(el, id, o); }
function fader(el, id, o) { el.classList.add('fader'); if (o.axis === 'x') el.classList.add('x'); el.innerHTML = '<i></i>'; return control(el, id, o); }
function button(el, id, down, up) {
  controls[id] = { down, up }; el.dataset.id = id;
  el.onpointerdown = (e) => { if (learning || e.button) return; el.setPointerCapture(e.pointerId); down(); };
  el.onpointerup = el.onpointercancel = () => !learning && up?.();
  // Tras un clic con el ratón, Espacio e Intro son del plato activo, no del último botón.
  el.onkeydown = (e) => { if ((e.key === 'Enter' || e.key === ' ') && !e.repeat && byKey) { e.preventDefault(); e.stopPropagation(); down(); } };
  el.onkeyup = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); up?.(); } };
}

// ---------- Platos ----------
const LOOPS = [0.5, 1, 2, 4, 8, 16];
function saveTrack(t) { if (t && !rehearsalTracks.has(t)) Library.save(t).catch(() => status('No se pudo guardar el cambio')); }
function hotcue(d, i) {
  if (!d.loaded) return;
  const c = d.track.cues ||= [];
  if (c[i] == null) {
    let p = d.pos; if (quant) p = Math.max(0, d.track.first + Math.round(d.beatPos(p)) * d.beat);
    c[i] = p; saveTrack(d.track);
  } else d.jump(c[i], quant);
  paintDeck(d);
}
function cueDown(d) {
  if (!d.loaded) return;
  if (d.playing) { d.play(false); d.seek(d.cue); }
  else if (Math.abs(d.pos - d.cue) < 0.02 * sr) { d.preview = true; d.play(true); }
  else d.cue = d.pos;
  paintDeck(d);
}
function cueUp(d) { if (d.preview) { d.preview = false; d.play(false); d.seek(d.cue); paintDeck(d); } }
function playBtn(d) { if (d.preview) d.preview = false; else d.play(); paintDeck(d); }
function syncBtn(d) {
  if (!d.sync && !other(d).loaded) return status('Carga una pista en el otro plato para sincronizar');
  if (d.sync) d.pitch = clamp(d.rate - 1, -d.range, d.range);
  d.sync = !d.sync; if (d.sync) { const o = other(d); if (o.sync) { o.pitch = o.rate - 1; o.sync = false; paintDeck(o); } }
  paintDeck(d);
}
function loopBtn(d, b) { if (d.loaded) { d.setLoop(d.loop?.beats === b ? null : b, quant); paintDeck(d); } }
function fxBtn(d) { d.fx.st.on = !d.fx.st.on; d.fx.apply(); paintDeck(d); }

function buildDeck(d) {
  const n = d.name, el = d.el = $(`[data-deck=${n}]`);
  el.innerHTML = `
  <div class="info"><div class="id" aria-label="Plato ${n}">${n}</div><div class="t"><div class="title">Sin pista</div><div class="artist">Arrastra una pista aquí</div></div>
    <div class="num"><div class="time">0:00</div><div class="sub key"></div></div><div class="num tempo"><div class="bpm">–</div><div class="sub">BPM <span class="pct">0,0 %</span></div></div></div>
  <canvas class="over" aria-label="Vista general de la pista del plato ${n}"></canvas>
  <div class="body"><canvas class="jog" title="Arrastra para mover la pista. Sonando, el borde solo la frena o la empuja"></canvas>
    <div class="mid"><div class="cue-bank"><span>Hot cues</span><div class="cues">${CUES.map((c, i) => `<button aria-label="Hot cue ${i + 1} del plato ${n}" style="--k:${c}">${i + 1}</button>`).join('')}</div></div>
      <div class="row"><span class="lbl">Loop</span>${LOOPS.map((b) => `<button data-loop="${b}">${b === 0.5 ? '½' : b}</button>`).join('')}</div>
      <div class="row"><span class="lbl">Saltar</span><button class="jb">−4</button><button class="jf">+4</button></div>
      <div class="row grid-tools"><span class="lbl">Rejilla</span><button class="gl" title="Mover la rejilla atrás">‹</button><button class="gr" title="Mover la rejilla adelante">›</button><button class="half" title="Mitad de BPM">÷2</button><button class="dbl" title="Doble de BPM">×2</button><button class="tap" title="Marca el pulso con toques">Tap</button></div>
      <div class="row"><span class="lbl">Efecto</span><select class="fxt" aria-label="Efecto"><option value="echo">Eco</option><option value="reverb">Reverb</option><option value="flanger">Flanger</option><option value="gate">Gate</option><option value="phaser">Phaser</option><option value="dist">Distorsión</option><option value="robot">Robot</option></select>
        <select class="fxb" aria-label="Pulsos del efecto"><option value="0.25">¼</option><option value="0.5" selected>½</option><option value="0.75">¾</option><option value="1">1</option></select><button class="fxo">Activar</button><div class="fxa"></div></div>
    </div>
    <div class="pitch"><button class="rng">±8</button><div class="pf"></div><button class="kl" title="Mantiene el tono al cambiar el tempo">Tono</button></div></div>
  <div class="transport"><button class="cue">Cue</button><button class="play">Reproducir</button><button class="sync">Sync</button></div>`;
  const q = (s) => $(s, el);
  $$('.cues button', el).forEach((b, i) => { button(b, `${n}.hc${i + 1}`, () => hotcue(d, i)); b.oncontextmenu = (e) => { e.preventDefault(); if (d.track?.cues) { d.track.cues[i] = null; saveTrack(d.track); paintDeck(d); } }; });
  $$('[data-loop]', el).forEach((b) => button(b, `${n}.loop${b.dataset.loop}`, () => loopBtn(d, +b.dataset.loop)));
  button(q('.jb'), `${n}.back`, () => d.loaded && d.seek(d.pos - 4 * d.beat)); button(q('.jf'), `${n}.fwd`, () => d.loaded && d.seek(d.pos + 4 * d.beat));
  const grid = (fn) => () => { if (d.loaded) { fn(d.track); d.track.first = ((d.track.first % d.beat) + d.beat) % d.beat; saveTrack(d.track); renderRows(); } };
  button(q('.gl'), `${n}.gridL`, grid((t) => { t.first -= 0.005 * sr; })); button(q('.gr'), `${n}.gridR`, grid((t) => { t.first += 0.005 * sr; }));
  button(q('.half'), `${n}.half`, grid((t) => { t.bpm /= 2; })); button(q('.dbl'), `${n}.double`, grid((t) => { t.bpm *= 2; }));
  let taps = [];
  button(q('.tap'), `${n}.tap`, () => {
    const now = performance.now(); if (taps.length && now - taps.at(-1) > 2000) taps = []; taps.push(now);
    if (taps.length > 3) grid((t) => { const p = d.pos; t.bpm = Math.round(600000 * (taps.length - 1) / (now - taps[0]) / d.rate) / 10; t.first = p; })();
  });
  q('.fxt').onchange = (e) => { d.fx.st.type = e.target.value; d.fx.apply(); e.target.blur(); };
  q('.fxb').onchange = (e) => { d.fx.st.beats = +e.target.value; d.fx.apply(); e.target.blur(); };
  button(q('.fxo'), `${n}.fx`, () => fxBtn(d)); knob(q('.fxa'), `${n}.fxamt`, { v: 0.5, label: '', on: (v) => { d.fx.st.amt = v; d.fx.apply(); } }); q('.fxa').setAttribute('aria-label', 'Cantidad de efecto');
  button(q('.cue'), `${n}.cue`, () => cueDown(d), () => cueUp(d)); button(q('.play'), `${n}.play`, () => playBtn(d)); button(q('.sync'), `${n}.sync`, () => syncBtn(d));
  button(q('.kl'), `${n}.keylock`, () => { d.setKeylock(!d.keylock); paintDeck(d); });
  // Arriba = más rápido
  d.pf = fader(q('.pf'), `${n}.pitch`, { v: 0.5, label: `Tempo ${n}`, on: (v) => { if (d.sync) { d.sync = false; paintDeck(d); } d.pitch = Math.abs(v - 0.5) < 0.004 ? 0 : (v - 0.5) * 2 * d.range; } });
  button(q('.rng'), `${n}.range`, () => { const r = [0.08, 0.16, 0.5]; d.range = r[(r.indexOf(d.range) + 1) % 3]; d.pitch = clamp(d.pitch, -d.range, d.range); paintDeck(d); });

  const ov = q('.over'), go = (e) => { if (d.loaded) { const r = ov.getBoundingClientRect(); d.jump((e.clientX - r.left) / r.width * d.n, quant); } };
  ov.onpointerdown = (e) => { // clic salta; arrastrando recorre la pista
    if (e.button || !d.loaded || learning) return; const target = activeDeck(n); go(e); ov.setPointerCapture(e.pointerId); const x0 = e.clientX; let moved = false;
    ov.onpointermove = (m) => { if (target !== activeDeck(n)) return; if (!moved && Math.abs(m.clientX - x0) < 3) return; moved = true; const r = ov.getBoundingClientRect(); target.seek(clamp((m.clientX - r.left) / r.width, 0, 0.9995) * target.n); };
    ov.onpointerup = ov.onpointercancel = () => { ov.onpointermove = null; };
  };
  const jog = q('.jog'); jog.dataset.id = `${n}.jog`;
  jog.onpointerdown = (e) => {
    if (!d.loaded || learning) return; jog.setPointerCapture(e.pointerId);
    const target = activeDeck(n);
    const r = jog.getBoundingClientRect(), cx = r.left + r.width / 2, cy = r.top + r.height / 2, ang = (m) => Math.atan2(m.clientY - cy, m.clientX - cx);
    e.preventDefault(); jog.classList.add('grab'); // sonando, el borde empuja; en pausa, todo el disco mueve la pista
    const edge = target.playing && Math.hypot(e.clientX - cx, e.clientY - cy) > r.width * 0.44; let a = ang(e);
    if (!edge) target.scratch(true);
    jog.onpointermove = (m) => { if (target !== activeDeck(n)) return; let da = ang(m) - a; a += da; if (da > Math.PI) da -= 2 * Math.PI; if (da < -Math.PI) da += 2 * Math.PI; if (edge) target.bend = clamp(target.bend + da * 0.12, -0.12, 0.12); else target.move(da / (2 * Math.PI) * 1.8 * sr); };
    jog.onpointerup = jog.onpointercancel = () => { jog.onpointermove = null; jog.classList.remove('grab'); if (!edge) target.scratch(false); };
  };
  el.ondragover = (e) => { e.preventDefault(); el.classList.add('drop'); }; el.ondragleave = (e) => { if (!el.contains(e.relatedTarget)) el.classList.remove('drop'); };
  el.ondrop = async (e) => {
    e.preventDefault(); e.stopPropagation(); el.classList.remove('drop'); const id = e.dataTransfer.getData('text/hz404');
    if (id) return put(d, byId(id));
    const videoId = e.dataTransfer.getData('application/x-404hz-youtube');
    if (videoId) return openYoutubeResult(videoId, d);
    const target = activeDeck(n), [t] = await importFiles([...e.dataTransfer.files]); if (t && target === activeDeck(n)) put(d, t);
  };
  Engine.decks[n].onend = () => { if (!sandbox) paintDeck(d); };
}
function paintDeck(d) {
  const q = (s) => $(s, d.el), on = (s, v) => q(s).classList.toggle('on', !!v);
  q('.title').textContent = d.track?.title || 'Sin pista';
  q('.artist').textContent = d.track ? d.track.artist || 'Artista desconocido' : 'Arrastra una pista aquí';
  q('.key').textContent = d.track?.key || '';
  if (!d.loaded) { q('.time').textContent = '0:00'; q('.bpm').textContent = '–'; q('.pct').textContent = '0,0 %'; }
  $$('.cues button', d.el).forEach((b, i) => b.classList.toggle('set', d.track?.cues?.[i] != null));
  $$('[data-loop]', d.el).forEach((b) => b.classList.toggle('on', d.loop?.beats === +b.dataset.loop));
  on('.play', d.playing); q('.play').textContent = d.playing ? 'Pausa' : 'Reproducir'; on('.sync', d.sync); on('.kl', d.keylock); on('.fxo', d.fx.st.on);
  q('.fxt').value = d.fx.st.type; q('.fxb').value = d.fx.st.beats;
  $(`[data-id="${d.name}.pfl"]`).classList.toggle('on', !!d.monitor);
  q('.rng').textContent = `±${d.range * 100}`; d.pf.set(0.5 + (d.sync ? clamp(d.rate - 1, -d.range, d.range) : d.pitch) / d.range / 2, true);
}

// ---------- Mezclador ----------
for (const d of D) {
  const n = d.name, s = document.createElement('div'); s.className = `strip ${n}`;
  s.innerHTML = `<div class="channel-label">Canal ${n}</div><div class="eq"></div><div class="vol"><div class="tr"></div><div class="lv"><canvas width="7" height="132" aria-label="Nivel del canal ${n}"></canvas><div class="vf"></div></div><button title="Preescucha en auriculares (la salida se elige en Audio)">Oír</button></div>`;
  for (const [k, l, fn] of [['high', 'Agudos', (v) => d.eq('high', v)], ['mid', 'Medios', (v) => d.eq('mid', v)], ['low', 'Graves', (v) => d.eq('low', v)], ['filter', 'Filtro', (v) => d.filter(v)]]) {
    const e = document.createElement('div'); $('.eq', s).append(e); knob(e, `${n}.${k}`, { v: 0.5, label: `${l} · ${n}`, on: fn });
  }
  knob($('.tr', s), `${n}.gain`, { v: 0.5, label: `Gain · ${n}`, on: (v) => d.trim(v) }); fader($('.vf', s), `${n}.vol`, { v: 1, label: `Volumen ${n}`, on: (v) => d.volume(v) });
  const b = $('button', s); button(b, `${n}.pfl`, () => { d.cueOn(!d.monitor); b.classList.toggle('on', d.monitor); });
  d.vu = $('canvas', s); $('.strips').append(s);
}
let learning = false;
const xf = fader($('[data-fader=xfader]'), 'xfader', { v: 0.5, axis: 'x', label: 'Crossfader', on: Engine.crossfade });
for (const [k, fn] of [['master', Engine.masterVol], ['cuevol', Engine.cueVol], ['cuemix', Engine.cueMix], ['sampvol', Engine.samplerVol]]) { const e = $(`[data-knob=${k}]`); knob(e, k, { v: +e.dataset.v, label: e.dataset.label, on: fn }); }
Engine.PADS.forEach((_, i) => { const b = document.createElement('button'); $('#pads').append(b); button(b, `pad${i + 1}`, () => firePad(i), () => Engine.padUp(i)); });
D.forEach(buildDeck);

// ---------- Botones generales ----------
const top_ = {
  quant: () => (quant = !quant),
  rec: (b) => { if (vrec) { status('Detén primero la grabación de vídeo'); return false; } const on = Engine.record(); b.textContent = on ? 'Detener' : 'Grabar'; recAt = on ? Date.now() : 0; return on; },
  automix: () => { setAutomix(!auto.on); return auto.on; },
  midi: () => toggleLearn(), audio: () => { openAudio(); return false; }, phone: () => { openPhone(); return $('[data-btn=phone]').classList.contains('on'); }, settings: () => { openSettings(); return false; },
};
let recAt = 0;
$$('[data-btn]').forEach((b) => { b.onclick = () => b.classList.toggle('on', !!top_[b.dataset.btn](b)); });

// ---------- Mando en el teléfono ----------
const host = window.hzHost; let phoneOn = false, libT = 0;
const cpuValue = $('#cpu-value'), cpuMeter = $('#cpu-meter');
if (host?.cpu) {
  const pollCpu = async () => {
    try {
      const { ok } = await host.cpu();
      if (!Number.isFinite(ok)) throw new Error('CPU no disponible');
      cpuMeter.value = clamp(ok, 0, 100); cpuMeter.hidden = false;
      cpuValue.textContent = `${cpuMeter.value.toLocaleString('es-MX', { maximumFractionDigits: 1 })} %`;
    } catch { cpuValue.textContent = '—'; cpuMeter.hidden = true; }
    setTimeout(pollCpu, 1000);
  };
  host.cpu().catch(() => {}).finally(() => setTimeout(pollCpu, 1000));
} else $('.cpu').title = 'El uso de CPU está disponible en la app de escritorio';
const ask = async (p) => { const r = await p; if (r.error) throw new Error(r.error); return r.ok; };
function pushLib() { if (!phoneOn) return; clearTimeout(libT); libT = setTimeout(() => host.phonePush('lib', tracks.map((t) => ({ id: t.id, title: t.title, artist: t.artist || '', bpm: t.bpm || 0, key: t.key || '' })).sort((a, b) => a.title.localeCompare(b.title, 'es'))), 150); }
const PHONE_V = ['A', 'B'].flatMap((n) => ['pitch', 'high', 'mid', 'low', 'filter', 'vol'].map((k) => `${n}.${k}`)).concat('xfader', 'sampvol');
function pushState() {
  const d = {}; for (const x of D) d[x.name] = { title: x.track?.title || '', artist: x.track?.artist || '', bpm: x.loaded ? x.bpm : 0, pos: x.loaded ? x.pos / sr : 0, dur: x.loaded ? x.n / sr : 0 };
  host.phonePush('state', { d, col: COL, pads: $$('#pads button').map((b) => b.textContent), v: Object.fromEntries(PHONE_V.map((k) => [k, controls[k].v])), on: $$('[data-id].on,[data-id].set').map((b) => b.dataset.id) });
}
const phoneHeld = new Set();
function phoneCmd(l) {
  for (const m of l) {
    if (!m || typeof m !== 'object') continue; const c = Object.hasOwn(controls, m.id) ? controls[m.id] : null, n = m.n === 'A' || m.n === 'B' ? m.n : null;
    if (m.t === 'set' && c?.set && Number.isFinite(m.v)) c.set(m.v);
    else if (m.t === 'down' && c?.down) { phoneHeld.add(m.id); c.down(); } else if (m.t === 'up' && c?.down) { phoneHeld.delete(m.id); c.up?.(); }
    else if (m.t === 'touch' && n) midiApi.touch(n, !!m.v); else if (m.t === 'jog' && n && Number.isFinite(m.v)) midiApi.jog(n, clamp(m.v, -2, 2));
    else if (m.t === 'load' && n) { const t = tracks.find((x) => x.id === m.id); if (!t) continue; if (decks[n].playing) host.phonePush('msg', `El plato ${n} está sonando: páusalo antes de cargar`); else load(decks[n], t); }
    else if (m.t === 'hello' || m.t === 'gone') {
      if (m.t === 'gone') { for (const x of D) if (x.touched) midiApi.touch(x.name, false); phoneHeld.forEach((id) => controls[id].up?.()); phoneHeld.clear(); } // corte de wifi: suelta todo
      $('#pnote').textContent = m.n ? `${m.n} ${m.n === 1 ? 'teléfono conectado' : 'teléfonos conectados'}` : 'Esperando al teléfono…';
    }
  }
}
async function openPhone() {
  $('#phone').showModal(); $('#pqr').hidden = !host; if (!host) { $('#pnote').textContent = 'El mando necesita la app de escritorio.'; $('#poff').hidden = true; return; }
  try {
    if (!phoneOn) $('#pnote').textContent = 'Esperando al teléfono…'; const r = await ask(host.phoneStart()); if (!r.urls.length) throw new Error('este equipo no está conectado a ninguna red');
    if (!phoneOn) { phoneOn = true; host.phonePush('msg', ''); pushLib(); pushState(); } $('[data-btn=phone]').classList.add('on'); $('#pqr').src = r.qr; $('#purl').textContent = r.urls[0];
  } catch (e) { $('#pqr').hidden = true; $('#pnote').textContent = `No se pudo activar: ${e.message}`; }
}
$('#poff').onclick = async () => { phoneOn = false; await host.phoneStop(); $('[data-btn=phone]').classList.remove('on'); };
if (host) { host.onPhone(phoneCmd); setInterval(() => phoneOn && pushState(), 100); }

// ---------- Fuentes ----------
const fileOf = (r) => new File([r.data], r.name, { type: /\.(mp4|mov|m4v)$/i.test(r.name) ? 'video/mp4' : '' });
const srow = (text, small, label, fn) => { const r = document.createElement('div'), s = document.createElement('span'), b = document.createElement('button'), x = document.createElement('small'); r.className = 'srow'; s.textContent = text; x.textContent = small; b.textContent = label; b.onclick = () => fn(b); r.append(s, x, b); return r; };
async function importList(l, b) {
  b.disabled = true; let ok = 0, bad = 0; for (const [i, t] of l.tracks.entries()) { b.textContent = `${i + 1} de ${l.tracks.length}`; try { const r = await ask(host.readTrack(t.file)), a = await importFiles([fileOf(r)], { list: l.name, meta: { title: t.title, ...(t.artist && { artist: t.artist }) } }); a.length ? ok++ : bad++; } catch { bad++; } }
  b.textContent = 'Importada'; status(`${l.name}: ${ok} pistas${bad ? `, ${bad} no se pudieron leer` : ''}`); renderRows();
}
const showLists = (ls) => $('#slists').replaceChildren(...ls.map((l) => srow(l.name, `${l.tracks.length} pistas`, 'Importar', (b) => importList(l, b))));
$('#sopen').onclick = async () => { try { const l = await ask(host.openList()); if (l) { showLists(l); if (!l.length) status('Ese archivo no contiene pistas locales'); } } catch (e) { status(`No se pudo abrir: ${e.message}`); } };
const ynote = (t) => { $('#ynote').textContent = t; };
$('#yform').onsubmit = (e) => {
  e.preventDefault();
  const q = $('#yq').value.trim(); if (!q || !host) return;
  if (youtubeRefId(q)) { openYoutubePane(q); return searchYoutube(q); }
  return searchSites(q);
};
if (!host) { for (const s of ['#sopen', '#ysite', '#yq', '#yform button']) $(s).disabled = true; ynote('Las fuentes necesitan la app de escritorio.'); }

// ---------- Biblioteca ----------
const SR_FIX = (t) => { if (t.sr && t.sr !== sr) { const k = sr / t.sr; t.first *= k; t.cues = (t.cues || []).map((c) => (c == null ? null : c * k)); t.stale = true; } return t; };
function visible() {
  const ok = matcher($('#search').value), val = (x) => (typeof x === 'string' ? x : x || 0);
  return inFolder().filter(ok).sort((a, b) => sort.d * (typeof a[sort.k] === 'number' || typeof b[sort.k] === 'number' ? (a[sort.k] || 0) - (b[sort.k] || 0) : String(val(a[sort.k]) || '').localeCompare(String(val(b[sort.k]) || ''), 'es')));
}
const preview = { media: null, id: null, url: null, revision: 0, pending: false };
const previewBtn = $('#prelisten-play'), previewSeek = $('#prelisten-seek');
const selectedTrack = () => byId(sel);
function paintPrelisten() {
  const t = selectedTrack(), a = preview.id === t?.id && preview.media;
  const playing = !!a && !a.paused && !a.ended;
  $('#prelisten-title').textContent = t?.title || 'Selecciona una pista';
  previewBtn.textContent = playing ? 'Pausar' : 'Preescuchar';
  previewBtn.setAttribute('aria-pressed', playing);
  previewBtn.disabled = !!sandbox || preview.pending || !t || !!t.demo;
  previewSeek.disabled = !a || !Number.isFinite(a.duration);
  previewSeek.max = a && Number.isFinite(a.duration) ? a.duration : 1;
  previewSeek.value = a?.currentTime || 0;
  $('#prelisten-time').value = fmt(a?.currentTime || 0);
}
function stopPrelisten() {
  preview.revision++; preview.pending = false; preview.id = null;
  if (preview.media && preview.url) {
    preview.media.pause(); preview.media.removeAttribute('src'); preview.media.load();
    URL.revokeObjectURL(preview.url); preview.url = null;
  }
  paintPrelisten();
}
function selectTrack(id) {
  if (sel !== id) { sel = id; stopPrelisten(); preload(byId(id)); }
  $$('#rows tr').forEach((r) => r.classList.toggle('sel', r.dataset.track === id));
}
previewBtn.onclick = async () => {
  const t = selectedTrack();
  if (!t || t.demo || sandbox || preview.pending) return;
  if (audioBusy || audioNow.mode === 'off') return status('Configura la salida de audífonos en Audio para preescuchar.');
  if (preview.id === t.id && !preview.media.paused) { preview.media.pause(); return; }
  const revision = ++preview.revision, newSource = preview.id !== t.id;
  preview.id = t.id;
  preview.pending = true; paintPrelisten();
  try {
    await ctx.resume();
    if (revision !== preview.revision) return;
    if (!preview.media) {
      const el = new Audio(); Engine.routePrelisten(el); preview.media = el;
      for (const event of ['loadedmetadata', 'timeupdate', 'play', 'pause', 'ended']) el.addEventListener(event, paintPrelisten);
    }
    if (newSource) {
      const blob = t.disk ? fileOf(await ask(host.diskRead(t.disk))) : await Library.audio(t.id);
      if (revision !== preview.revision) return;
      if (!blob) throw new Error('Falta el archivo de audio.');
      preview.url = URL.createObjectURL(blob); preview.media.src = preview.url;
    }
    await preview.media.play();
    if (revision === preview.revision) status('');
  } catch (e) {
    if (revision === preview.revision) { stopPrelisten(); status(`No se pudo preescuchar: ${e.message}`); }
  } finally {
    if (revision === preview.revision) { preview.pending = false; paintPrelisten(); }
  }
};
previewSeek.oninput = (e) => { if (preview.media && !previewSeek.disabled) preview.media.currentTime = Number(e.target.value); };
let typing = false; // se estaba escribiendo en el buscador al pulsar una fila
function renderRows() {
  $$('th[data-sort]').forEach((h) => { if (h.dataset.sort === sort.k) h.setAttribute('aria-sort', sort.d > 0 ? 'ascending' : 'descending'); else h.removeAttribute('aria-sort'); });
  pushLib(); renderTree(); paintSideview(); const rows = visible(); paintBar(rows.length);
  if (preview.id !== null && preview.id !== selectedTrack()?.id) stopPrelisten(); else paintPrelisten();
  const live = D.find((d) => d.playing) || D.find((d) => d.loaded);
  $('#rows').replaceChildren(...rows.map((t) => {
    const tr = document.createElement('tr'); tr.dataset.track = t.id; tr.draggable = true; tr.className = t.id === sel ? 'sel' : '';
    const act = document.createElement('td');
    for (const d of D) { const b = document.createElement('button'); b.textContent = d.name; b.className = `l${d.name.toLowerCase()}`; b.title = `Cargar en ${d.name}`; b.onclick = (e) => { e.stopPropagation(); put(d, t); }; act.append(b); }
    act.append(make('button', { className: 'lq', textContent: '+', title: 'Añadir a Automix', onclick: (e) => { e.stopPropagation(); queueTracks([t]); } })); if (t.source) tr.title = `${t.artist}, ${t.license || 'Creative Commons'}, ${t.source}`;
    const cell = (x) => { const c = document.createElement('td'); c.textContent = x; return c; };
    const bpm = cell(t.bpm ? t.bpm.toFixed(1) : t.disk ? '' : '…'), key = cell(t.key || ''), del = document.createElement('td'), x = document.createElement('button');
    if (live?.track && live.track !== t && t.bpm) { if (Math.abs(t.bpm / live.bpm - 1) < 0.06) bpm.className = 'match'; if (t.key && t.key === live.track.key) key.className = 'match'; }
    if (folder.k === 'list') { x.textContent = 'Sacar'; x.title = 'Sacar de esta lista; la pista sigue en la biblioteca'; x.style.fontWeight = 400; x.onclick = (e) => { e.stopPropagation(); t.lists = t.lists.filter((l) => l !== folder.v); saveTrack(t); renderRows(); }; del.append(x); }
    else if (!t.demo && !t.disk) { x.textContent = 'Quitar'; x.style.fontWeight = 400; x.onclick = async (e) => { e.stopPropagation(); await Library.remove(t.id); pcm.delete(t.id); tracks = tracks.filter((o) => o !== t); removeSideTrack('staged', t.id); removeSideTrack('queue', t.id); renderRows(); }; del.append(x); }
    tr.append(act, cell(t.video ? `${t.title} (vídeo)` : t.title), cell(t.artist), bpm, key, cell(t.dur ? fmt(t.dur) : ''), del);
    tr.onclick = () => { selectTrack(t.id); if (typing) $('#search').focus(); }; tr.onpointerdown = () => { typing = document.activeElement === $('#search'); };
    tr.ondblclick = () => put(D.find((d) => !d.playing) || decks.B, t); tr.ondragstart = (e) => e.dataTransfer.setData('text/hz404', t.id);
    return tr;
  }));
}
async function decode(blob) {
  const b = await ctx.decodeAudioData(await blob.arrayBuffer());
  return { L: b.getChannelData(0).slice(), R: b.getChannelData(b.numberOfChannels > 1 ? 1 : 0).slice() };
}
// Motor en Rust (solo en la app de escritorio). mode: pcm = audio, scan = análisis, both = los dos.
// Devuelve null si no puede con el archivo (Opus, por ejemplo) y entonces decodifica el navegador.
async function rust(blob, mode, name = blob.name || '') {
  if (!host || /^video\//.test(blob.type) || /\.(mp4|m4a|m4v|mov|aac|webm|mkv|opus)(\||$)/i.test(name)) return null; // esos los abre mejor Chromium
  try {
    const r = await fetch(`hz404://core/?sr=${sr}&ext=${(name.split('|')[0].match(/\.(\w{2,5})$/) || [])[1] || ''}&mode=${mode}`, { method: 'POST', body: blob }); if (!r.ok) return null;
    const b = await r.arrayBuffer(), h = new DataView(b), n = h.getUint32(4, true), k = h.getUint32(8, true), at = 16 + n * 8, out = {};
    if (h.getUint32(0) !== 0x485a3400 || b.byteLength < at + k * 3 + 8 || new Uint8Array(b)[b.byteLength - 1] !== 125) return null; // respuesta cortada: el JSON final siempre cierra con }
    if (n) { out.L = new Float32Array(b, 16, n); out.R = new Float32Array(b, 16 + n * 4, n); }
    if (k) { out.info = { ...JSON.parse(new TextDecoder().decode(new Uint8Array(b, at + k * 3))), wave: { lo: new Uint8Array(b, at, k).slice(), mi: new Uint8Array(b, at + k, k).slice(), hi: new Uint8Array(b, at + k * 2, k).slice() } }; }
    return out;
  } catch (e) { console.warn('motor', e); return null; }
}
// Las últimas pistas decodificadas se quedan en memoria: volver a cargarlas es inmediato.
const pcm = new Map(), opening = new Map(), PCM_MAX = 40e6; // muestras por canal en total, unos 320 MB
function remember(id, a) {
  pcm.delete(id); pcm.set(id, a); let n = 0; for (const x of pcm.values()) n += x.L.length;
  for (const [k, x] of pcm) { if (n <= PCM_MAX || pcm.size < 2) break; pcm.delete(k); n -= x.L.length; }
}
function openPcm(t) { // decodifica una sola vez aunque se pida a la vez desde la precarga y desde el plato
  if (pcm.has(t.id)) { const a = pcm.get(t.id); remember(t.id, a); return Promise.resolve(a); }
  if (!opening.has(t.id)) opening.set(t.id, (async () => { try {
    let a; if (t.demo) a = await Engine.job({ demo: t.demo, sr }); else {
      const blob = t.disk ? fileOf(await ask(host.diskRead(t.disk))) : await Library.audio(t.id); if (!blob) throw new Error('falta el audio');
      a = await rust(blob, (t.wave && !t.stale) || measured.has(t.id) ? 'pcm' : 'both', t.id) || await decode(blob);
    }
    a = { L: a.L, R: a.R, info: a.info }; remember(t.id, a); return a;
  } finally { opening.delete(t.id); } })());
  return opening.get(t.id);
}
// El plato se queda con las muestras, así que siempre recibe una copia.
async function getAudio(t, analyze) {
  const a = await openPcm(t), r = analyze ? a.info || await Engine.job({ L: a.L, R: a.R, sr, analyze }) : {};
  return { ...r, L: a.L.slice(), R: a.R.slice() };
}
let ahead = 0;
function preload(t) { clearTimeout(ahead); if (t && !pcm.has(t.id)) ahead = setTimeout(() => { if (sel === t.id) openPcm(t).catch(() => {}); }, 180); }
async function analyze(t) {
  const known = measured.get(t.id), r = known ? { ...known, ...(await getAudio(t)) } : await getAudio(t, true), had = t.bpm;
  Object.assign(t, { wave: r.wave, dur: r.dur, sr, key: r.key, stale: false }); if (!had) Object.assign(t, { bpm: r.bpm, first: r.first });
  saveTrack(t); return r;
}
// Poner una pista a mano cierra el buscador: el teclado vuelve a los platos. Lo buscado se queda en la lista.
function put(d, t) { if (document.activeElement?.matches('input,select,textarea')) document.activeElement.blur(); return load(d, t); }
async function load(d, t, canCommit = () => true) {
  if (!t) return; if (t.disk && !(t = await fromDisk(t))) return false;
  const target = activeDeck(d.name), session = sandbox;
  if (session && t.video) return sandboxNote('Sal de Sandbox para cargar vídeo.');
  ctx.resume(); const token = ++target.token;
  target.loading = token;
  const message = `Cargando ${t.title}…`;
  status(message);
  try {
    await Engine.ready;
    const r = t.wave && !t.stale ? await getAudio(t) : await analyze(t);
    if (token !== target.token || session !== sandbox || !canCommit()) return;
    if (Video.ok && !session) {
      if (t.video) { const blob = await Library.audio(t.id); if (token !== target.token || session !== sandbox || !canCommit()) return; Video.attach(d, blob, () => status(`${t.title}: este equipo no puede mostrar su imagen (suele pasar con HEVC). Suena, y se ve el visual del plato. Conviértelo a MP4 H.264 para verlo.`)); }
      else Video.detach(d);
    }
    target.load(session ? draftTrack(t, session) : t, r.L, r.R); d.overview = null; paintDeck(d); renderRows(); status(''); return true;
  } catch (e) { console.error(e); if (session === sandbox && token === target.token && canCommit()) status(`No se pudo abrir ${t.title}: ${e.message}`); return false; }
  finally {
    if (target.loading === token) target.loading = null;
    if ($('#status').textContent === message) status('');
  }
}
async function importFiles(files, extra = {}) {
  files = files.filter((f) => /^(audio|video)\//.test(f.type) || /\.(mp4|webm|mov|m4v|mp3|flac|wav|ogg|m4a|aac|opus|aiff?)$/i.test(f.name));
  if (!files.length) { status('No encontré archivos de audio ni vídeo'); return []; }
  const added = [], failed = [];
  for (const [i, f] of files.entries()) {
    status(`Analizando ${i + 1} de ${files.length}: ${f.name}`);
    const id = `${f.name}|${f.size}`, old = tracks.find((t) => t.id === id); if (old) { if (extra.list && !old.lists?.includes(extra.list)) { (old.lists ||= []).push(extra.list); saveTrack(old); } added.push(old); continue; }
    const t = { id, ...(await Library.tags(f)), ...extra.meta, added: Date.now(), lists: extra.list ? [extra.list] : [], cues: [], video: f.type.startsWith('video/') || /\.(mp4|mov|m4v)$/i.test(f.name) };
    try { await Library.saveAudio(id, f); await analyze(t); tracks.push(t); added.push(t); renderRows(); }
    catch (e) { console.error(e); failed.push(f.name); Library.remove(id).catch(() => {}); }
  }
  status(failed.length ? `No se pudieron importar: ${failed.join(', ')}` : `${added.length} ${added.length === 1 ? 'pista lista' : 'pistas listas'}`);
  return added;
}
$('#add').onclick = () => $('#files').click(); $('#addDir').onclick = () => $('#dir').click();
for (const s of ['#files', '#dir']) $(s).onchange = (e) => { importFiles([...e.target.files]); e.target.value = ''; };
$$('th[data-sort]').forEach((h) => {
  h.tabIndex = 0;
  h.onclick = () => { sort = { k: h.dataset.sort, d: sort.k === h.dataset.sort ? -sort.d : 1 }; renderRows(); };
  h.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); h.click(); } };
});
document.ondragover = (e) => e.preventDefault(); document.ondrop = (e) => { e.preventDefault(); if (e.dataTransfer.files.length) importFiles([...e.dataTransfer.files]); };

// ---------- Panel de preparación y Automix ----------
const sideLists = { staged: [], queue: [] };
try {
  const saved = JSON.parse(localStorage.getItem('hz404.sideLists') || '{}');
  for (const kind of Object.keys(sideLists)) if (Array.isArray(saved?.[kind])) {
    sideLists[kind] = [...new Set(saved[kind].filter((id) => typeof id === 'string'))];
  }
} catch { /* una copia dañada se abre vacía */ }
const auto = { on: false, fade: null, busy: false, queue: false, generation: 0, manual: false };
const sideTracks = (kind) => sideLists[kind].map((id) => tracks.find((t) => t.id === id)).filter(Boolean);
const saveSideLists = () => { localStorage.setItem('hz404.sideLists', JSON.stringify(sideLists)); paintSideview(); };
function putSideTrack(kind, id, before, reorder = false) {
  const file = diskTracks.find((t) => t.id === id); if (file && !tracks.some((t) => t.id === id)) return fromDisk(file).then((t) => t && putSideTrack(kind, t.id, before));
  if (id === before || !tracks.some((t) => t.id === id)) return;
  const list = sideLists[kind];
  const old = list.indexOf(id);
  if (old >= 0 && !before && !reorder) return;
  if (old >= 0) list.splice(old, 1);
  const at = list.indexOf(before);
  list.splice(at < 0 ? list.length : at, 0, id);
  if (kind === 'queue' && auto.on) auto.queue = true;
  saveSideLists();
}
function removeSideTrack(kind, id) {
  const at = sideLists[kind].indexOf(id);
  if (at >= 0) { sideLists[kind].splice(at, 1); saveSideLists(); }
}
function paintSideview() {
  for (const kind of ['staged', 'queue']) {
    const rows = sideTracks(kind).map((t, i) => {
      const li = document.createElement('li'), title = document.createElement('button'), tools = document.createElement('div');
      li.draggable = true; li.dataset.track = t.id;
      title.className = 'side-track'; title.textContent = t.title; title.title = [t.title, t.artist].filter(Boolean).join(' · ');
      title.onclick = () => selectTrack(t.id);
      title.ondblclick = () => put(D.find((d) => !d.playing) || decks.B, t);
      li.ondragstart = (e) => e.dataTransfer.setData('text/hz404', t.id);
      const action = (label, hint, fn) => {
        const b = document.createElement('button'); b.textContent = label; b.title = hint; b.setAttribute('aria-label', hint); b.onclick = fn; tools.append(b); return b;
      };
      if (kind === 'staged') action('↗', `Enviar ${t.title} a Automix`, () => putSideTrack('queue', t.id));
      const up = action('↑', `Subir ${t.title}`, () => {
        const previous = sideTracks(kind)[i - 1]; if (previous) putSideTrack(kind, t.id, previous.id);
      });
      up.disabled = i === 0;
      action('×', `Quitar ${t.title} de la lista`, () => removeSideTrack(kind, t.id));
      li.append(title, tools); return li;
    });
    const list = $(`#${kind}-tracks`);
    if (!rows.length) {
      const empty = document.createElement('li'); empty.className = 'side-empty'; empty.textContent = 'Arrastra pistas aquí'; rows.push(empty);
    }
    list.replaceChildren(...rows);
  }
  $('#queue-run').textContent = auto.on ? 'Detener' : 'Iniciar';
  $('#queue-run').disabled = !!sandbox || (!auto.on && !sideTracks('queue').length);
}
function showSideview(kind) {
  $$('[data-side]').forEach((b) => b.setAttribute('aria-selected', b.dataset.side === kind));
  $$('[data-side-pane]').forEach((p) => { p.hidden = p.dataset.sidePane !== kind; });
}
$$('[data-side]').forEach((b) => { b.onclick = () => showSideview(b.dataset.side); });
$('.side-tabs').onkeydown = (e) => {
  if (!['ArrowLeft', 'ArrowRight'].includes(e.key)) return;
  const tabs = $$('[data-side]'), index = tabs.indexOf(e.target);
  if (index < 0) return;
  e.preventDefault(); e.stopPropagation();
  const next = tabs[(index + (e.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length];
  showSideview(next.dataset.side); next.focus();
};
for (const [kind, add] of [['staged', '#stage-add'], ['queue', '#queue-add']]) {
  $(add).onclick = () => { if (sel != null) putSideTrack(kind, sel); else status('Selecciona una pista de la biblioteca'); };
  const pane = $(`[data-side-pane=${kind}]`);
  pane.ondragover = (e) => {
    if ([...e.dataTransfer.types].includes('text/hz404')) { e.preventDefault(); e.dataTransfer.dropEffect = 'move'; }
  };
  pane.ondrop = (e) => {
    const id = e.dataTransfer.getData('text/hz404');
    if (id) { e.preventDefault(); e.stopPropagation(); putSideTrack(kind, id, e.target.closest('[data-track]')?.dataset.track, true); }
  };
}
$('#queue-run').onclick = () => setAutomix(!auto.on, true);
function setAutomix(on, useQueue = false) {
  if (on && sandbox) return;
  auto.on = on; auto.fade = null; auto.generation++; auto.manual = false;
  if (on) { auto.queue = useQueue || sideTracks('queue').length > 0; auto.manual = !D.some((d) => d.playing); }
  $('[data-btn=automix]').classList.toggle('on', on);
  paintSideview();
}
function nextTrack(after) {
  if (auto.queue) return sideTracks('queue')[0];
  const list = visible();
  return after ? list[(list.findIndex((t) => t.id === after.id) + 1) % list.length] : list.find((t) => t.id === sel) || list[0];
}
async function autoTick() {
  if (!auto.on || auto.busy) return;
  if (auto.fade) {
    const { from, to, start, end, t, len } = auto.fade, k = clamp((ctx.currentTime - t) / len, 0, 1);
    xf.set(start + (end - start) * k);
    if (k === 1) { from.play(false); to.pitch = 0; to.sync = false; paintDeck(from); paintDeck(to); auto.fade = null; }
    return;
  }
  const playing = D.filter((d) => d.playing), from = playing[0];
  if (playing.length > 1 || from?.loop) return;
  if (from && (from.n - from.pos) / sr / from.rate > Math.min(20, from.n / sr / from.rate / 3)) return;
  if (!from && !auto.queue && !auto.manual) return;
  const to = from ? other(from) : (xf.v > 0.5 ? decks.B : decks.A);
  const track = !from && !auto.queue && to.loaded ? to.track : nextTrack(from?.track);
  if (!track) { if (!from) setAutomix(false); return; }
  const generation = auto.generation, fromTrack = from?.track, queued = auto.queue;
  auto.busy = true;
  try {
    const current = () => generation === auto.generation && (!from || from.track === fromTrack) && (!queued || sideLists.queue.includes(track.id));
    const useLoaded = to.track?.id === track.id && !from;
    const loaded = useLoaded || await load(to, track, current);
    if (!current()) return;
    if (!loaded) { setAutomix(false); return; }
    auto.manual = false;
    const end = to === decks.B ? 1 : 0;
    if (!from?.playing) { if (auto.queue && useLoaded) to.seek(to.cue); to.play(true); xf.set(end); }
    else {
      const ratio = from.bpm / to.bpm;
      if ([ratio, ratio * 2, ratio / 2].some((v) => Math.abs(v - 1) < 0.08)) {
        if (from.sync) { from.pitch = from.rate - 1; from.sync = false; }
        to.sync = true; to.follow(from);
      }
      to.play(true);
      auto.fade = { from, to, start: xf.v, end, t: ctx.currentTime, len: clamp((from.n - from.pos) / sr / from.rate - 0.2, 0.25, 16) };
      paintDeck(from);
    }
    if (queued) removeSideTrack('queue', track.id);
    paintDeck(to);
  } finally { auto.busy = false; }
}

// ---------- MIDI ----------
const jogEnd = {};
const midiApi = {
  controls, status, learned: (wiz) => { $('.wait')?.classList.remove('wait'); if (wiz) step(1); }, progress: () => { $('#wnext').disabled = !Midi.touched; },
  changed: () => { autoAudio(); if (learning && wiz < 0) paintCtrl(); },
  touch(n, on) { const d = decks[n]; if (d.loaded) { clearTimeout(jogEnd[n]); d.touched = on; d.scratch(on); } },
  // turn = fracción de vuelta. Tocando: scratch. Sin tocar: empuja si suena, busca si está en pausa.
  jog(n, turn, edge) {
    const d = activeDeck(n); if (!d.loaded) return;
    if (d.touched && !edge) d.move(turn * 1.8 * sr);
    else if (d.playing) d.bend = clamp(d.bend + turn * 0.9, -0.12, 0.12);
    else if (!d.touched) { d.scratch(true); d.move(turn * 1.8 * sr); clearTimeout(jogEnd[n]); jogEnd[n] = setTimeout(() => d.scratch(false), 150); }
  },
  deck(n) { const d = decks[n]; return { playing: d.playing, fx: d.fx.st.on, pfl: !!$(`[data-id="${n}.pfl"]`)?.classList.contains('on') }; },
  // Jog sin sensor de tacto: en pausa busca; sonando solo hace scratch con Vinyl o con el volumen a cero.
  vinylJog(n, turn, vinyl) {
    const d = activeDeck(n); if (!d.loaded || (d.playing && !vinyl && d.vol > 0)) return;
    if (!d.scratching) d.scratch(true); d.move(turn * 1.8 * sr * (d.playing ? 2 : 1)); clearTimeout(jogEnd[n]); jogEnd[n] = setTimeout(() => d.scratch(false), 60);
  },
  // Acciones con estado del CMD Studio 2A. v: pulsado (botón) o ±1 (mando giratorio).
  action(n, name, v, st) {
    if (name === 'vinyl' || name === 'mode') { if (v) { st[name] = !st[name]; status(name === 'vinyl' ? `Vinyl ${st.vinyl ? 'activado: el jog hace scratch' : 'desactivado'}` : `Los mandos Pitch ahora ${st.mode ? 'cambian el tempo' : 'recorren la biblioteca'}`); } return; }
    if (name === 'up' || name === 'down') { if (v) midiApi.browse(name === 'up' ? -1 : 1); return; }
    if (name === 'tab') { if (v) { const l = $$('[data-tab]'); showTab(l[(l.findIndex((b) => b.classList.contains('on')) + 1) % l.length].dataset.tab); } return; }
    const d = decks[n], fxMode = st.fx[n], nudge = (id, k) => controls[`${n}.${id}`].set(controls[`${n}.${id}`].v + v * k);
    if (name === 'loops' || name === 'effects') { if (v) st.fx[n] = name === 'effects'; return; }
    if (name === 'knob') {
      if (!v) return; if (fxMode) return nudge(d.fx.st.on ? 'fxamt' : 'filter', 0.02); if (!st.mode) return midiApi.browse(v);
      if (d.sync) d.pitch = d.rate - 1; d.sync = false; d.pitch = clamp(d.pitch + v * 0.0005, -d.range, d.range); return paintDeck(d);
    }
    if (name === 'bendUp' || name === 'bendDown') { const k = name === 'bendUp' ? 1 : -1; if (!v) d.hold = 0; else if (d.playing) d.hold = 0.04 * k; else if (d.loaded) d.seek(d.pos + k * d.n * 0.001); return; }
    if (!v || (!d.loaded && !fxMode)) return;
    if (name === 'sync') { d.tapSync(other(d)); saveTrack(d.track); }
    else if (fxMode) {
      const sel = $('.fxt', d.el), len = sel.options.length;
      if (name === 'b1' || name === 'b2') { sel.selectedIndex = (sel.selectedIndex + (name === 'b1' ? len - 1 : 1)) % len; d.fx.st.type = sel.value; d.fx.apply(); status(`Plato ${n}: ${sel.selectedOptions[0].text}`); }
      else if (name === 'b3') fxBtn(d); else { if (d.fx.st.on) fxBtn(d); controls[`${n}.filter`].set(0.5); }
    } else if (name === 'b1' || name === 'b2') { if (d.loop) d.setLoop(clamp(d.loop.beats * (name === 'b1' ? 0.5 : 2), 0.125, 64)); }
    else if (name === 'b3') d.setLoop(d.loop?.beats === 4 ? null : 4, true); else d.reloop();
    paintDeck(d);
  },
  // Arranque CC v3: deja la mesa a cero. Nunca actúa si algo está sonando.
  start() {
  if (sandbox || localStorage.getItem('hz404.start') !== 'reset' || D.some((d) => d.playing)) return;
    for (const n of ['A', 'B']) { controls[`${n}.vol`].set(0); controls[`${n}.filter`].set(0.5); if (midiApi.deck(n).pfl) controls[`${n}.pfl`].down(); if (decks[n].fx.st.on) fxBtn(decks[n]); }
    controls.cuemix.set(0); controls.cuevol.set(0.6); quant = false; $('[data-btn=quant]').classList.remove('on');
  },
  load(n) { if (decks[n].playing) return status(`El plato ${n} está sonando: páusalo antes de cargar otra pista`); put(decks[n], byId(sel) || visible()[0]); },
  browse(dir) { const l = visible(); if (!l.length) return; const k = l.findIndex((t) => t.id === sel); selectTrack(l[clamp(k + dir, 0, l.length - 1)].id); showTab('music'); $('#rows .sel')?.scrollIntoView({ block: 'nearest' }); },
};
function toggleLearn() {
  learning = !learning; document.body.classList.toggle('learn', learning); Midi.learn(learning); $('.wait')?.classList.remove('wait');
  $('#ctrl').hidden = !learning; wiz = -1; paintCtrl();
  if (learning) Midi.init(midiApi).then(paintCtrl).catch((e) => status(`Sin acceso a MIDI: ${e.message}`)); else status('');
  return learning;
}
// Asistente: recorre los mandos en orden; cada uno se puede saltar.
let wiz = -1;
const STEPS = ['A', 'B'].flatMap((n) => [['play', 'Pulsa Reproducir'], ['cue', 'Pulsa Cue'], ['sync', 'Pulsa Sync'], ['jog', 'Apoya la mano en el jog, gíralo una vuelta completa hacia delante y pulsa Listo'], ['pitch', 'Mueve el fader de tempo de punta a punta'], ['vol', 'Mueve el fader de volumen'], ['gain', 'Gira la ganancia (Gain o Trim)'], ['high', 'Gira los agudos'], ['mid', 'Gira los medios'], ['low', 'Gira los graves'], ['filter', 'Gira el filtro'], ['pfl', 'Pulsa la preescucha de auriculares'], ['load', 'Pulsa Cargar'], ['loop4', 'Pulsa Loop'], ['fx', 'Pulsa el botón de efecto'], ...[1, 2, 3, 4, 5, 6, 7, 8].map((i) => [`hc${i}`, `Pulsa el pad ${i}`])].map(([k, t]) => [`${n}.${k}`, `Plato ${n}: ${t.charAt(0).toLowerCase()}${t.slice(1)}`]));
STEPS.unshift(['xfader', 'Mueve el crossfader de lado a lado'], ['cuevol', 'Gira el volumen de audífonos (si al girarlo no pasa nada, no hace falta: pulsa No lo tiene)'], ['cuemix', 'Gira la mezcla de audífonos Cue/Master'], ['browse', 'Gira el mando de la biblioteca']);
function paintCtrl() {
  const names = Midi.names, run = wiz >= 0, now = $('#cdev').value; $('#cdev').replaceChildren(...(names.length ? names : ['Sin controlador']).map((n) => new Option(n, n, false, n === now))); $('#cdev').disabled = run; $('#cstart').hidden = run || !Midi.hasStarts($('#cdev').value); $('#cstart').value = localStorage.getItem('hz404.start') || 'live';
  $('#cmenu').hidden = run; $('#cwiz').hidden = !run; $('.wait')?.classList.remove('wait'); for (const b of ['#wstart', '#cimport', '#cexport', '#creset']) $(b).disabled = !names.length;
  if (!run) { $('#cstep').textContent = names.length ? 'Usa el asistente, o haz clic en un control y mueve su mando. Mayús + clic invierte; clic derecho borra.' : 'Conecta un controlador MIDI por USB; aparecerá aquí.'; return; }
  const [id, text] = STEPS[wiz]; $('#cstep').textContent = `${wiz + 1} de ${STEPS.length}. ${text}`; $('#wnext').hidden = !id.endsWith('.jog'); $('#wnext').disabled = true; $('#wback').disabled = !wiz;
  $(`[data-id="${id}"]`)?.classList.add('wait'); Midi.pick(id);
}
function step(d) { wiz += d; if (wiz >= STEPS.length) return stopWizard('Controlador configurado. Ya puedes usarlo.'); paintCtrl(); }
function stopWizard(t) { wiz = -1; Midi.learn(true); paintCtrl(); if (t) { toggleLearn(); $('[data-btn=midi]').classList.remove('on'); status(t); } }
$('#cdev').onchange = paintCtrl; $('#cstart').onchange = (e) => { localStorage.setItem('hz404.start', e.target.value); midiApi.start(); };
$('#wstart').onclick = () => { Midi.wizard(true); wiz = 0; paintCtrl(); }; $('#wback').onclick = () => step(-1); $('#wskip').onclick = () => step(1); $('#wstop').onclick = () => stopWizard('Se guardó lo que llevabas asignado.');
$('#wnext').onclick = () => { if (Midi.endJog()) step(1); };
$('#cimport').onclick = () => $('#cfile').click();
$('#cfile').onchange = async (e) => {
  const f = e.target.files[0], name = $('#cdev').value; e.target.value = ''; if (!f) return;
  try { const text = await f.text(), p = /\.json$/i.test(f.name) ? JSON.parse(text) : Midi.parseMap(text); if (!p.map || !Object.keys(p.map).length) throw new Error('no contiene mandos reconocibles'); $('#cstep').textContent = `${Midi.install(p, name)} mandos importados en ${name}. Prueba cada uno; lo que falte se completa con el asistente.`; }
  catch (err) { $('#cstep').textContent = `No se pudo importar ${f.name}: ${err.message}`; }
};
$('#cexport').onclick = () => { const n = $('#cdev').value, u = Midi.saved(n); if (!u) { $('#cstep').textContent = 'Aún no has cambiado nada en este controlador.'; return; } const a = document.createElement('a'); a.href = URL.createObjectURL(new Blob([JSON.stringify(u, null, 1)], { type: 'application/json' })); a.download = `${n.replace(/[^\w-]+/g, '_')}.json`; a.click(); };
$('#creset').onclick = () => { Midi.reset($('#cdev').value); $('#cstep').textContent = 'Asignaciones borradas. Si el modelo trae perfil, vuelve a usarse.'; };
document.addEventListener('pointerdown', (e) => {
  ctx.resume(); if (!learning || wiz >= 0) return; const el = e.target.closest('[data-id]'); if (!el) return; const id = el.dataset.id;
  if (e.button === 2) { Midi.forget(id); return status(`${id} sin asignar`); } if (e.shiftKey) { Midi.invert(id); return status(`${id}: sentido cambiado`); }
  $('.wait')?.classList.remove('wait'); el.classList.add('wait'); Midi.pick(id);
}, true);
document.addEventListener('contextmenu', (e) => { if (learning) { e.preventDefault(); e.stopPropagation(); } }, true);
if (localStorage.getItem('hz404.midiOn') || /Electron/.test(navigator.userAgent)) Midi.init(midiApi).catch((e) => console.warn('MIDI:', e.message));

// ---------- Salidas de audio ----------
let audioCfg = JSON.parse(localStorage.getItem('hz404.audio') || 'null'), audioNow = { out: '', mode: 'off', cue: '' }, audioCh = ctx.destination.maxChannelCount, autoDone = '';
const outputs = async () => (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audiooutput' && d.deviceId && !['default', 'communications'].includes(d.deviceId) && !d.label.startsWith('404Hz-'));
const rawOutput = async (label) => { for (let i = 0; i < 30; i++) { const d = (await navigator.mediaDevices.enumerateDevices()).find((x) => x.kind === 'audiooutput' && x.label === label); if (d) return d.deviceId; await new Promise((r) => setTimeout(r, 100)); } throw new Error('la salida no apareció'); };
let audioBusy = 0, audioSplit = false;
const HINT = /Linux/.test(navigator.userAgent) ? 'En Linux, elige para la tarjeta un perfil de 4 canales (Surround 4.0 o Pro Audio) en los ajustes de sonido.' : /Mac/.test(navigator.userAgent) ? 'En Mac, revisa en Configuración de Audio MIDI que el controlador aparezca con 4 salidas.' : 'En Windows, instala el controlador oficial del fabricante. Si muestra los audífonos como otra salida, elígela en la lista.';
let audioQ = Promise.resolve();
const applyAudio = (c) => (audioBusy++, audioQ = audioQ.then(async () => {
  try {
    stopPrelisten();
    if (sandbox) leaveSandbox('Sandbox se cerró al cambiar la salida de audio.');
    let r = await Engine.setOutputs(c);
    if (audioSplit) { audioSplit = false; await window.hzAudio.release(); }
    if (!r.ok && window.hzAudio) { // Linux: dos salidas estéreo sobre la misma tarjeta
      const dev = (await outputs()).find((d) => d.deviceId === c.out), two = await window.hzAudio.split(dev?.label || '');
      if (two) { audioSplit = true; await Engine.setOutputs({ out: await rawOutput(two.out), mode: 'device', cue: await rawOutput(two.cue) }); r = { ok: true, channels: 4 }; }
    }
    audioCh = r.channels; audioNow = r.ok ? c : { out: c.out, mode: 'off', cue: '' }; return r.ok || HINT; }
  catch (e) { console.error(e); audioNow = { out: '', mode: 'off', cue: '' }; await Engine.setOutputs(audioNow).catch(() => {}); return `No se pudo abrir esa salida: ${e.message}`; }
  finally { audioBusy--; }
}));
// ¿Esta salida pertenece al controlador MIDI? Compara las palabras propias del modelo.
function sameGear(midi, label) {
  const w = (t) => t.toLowerCase().split(/[^a-z0-9]+/).filter((x) => (x.length > 2 || /^(\d[a-z]|[a-z]\d)$/.test(x)) && !/^(midi|usb|audio|port|device|controller|output|analog|stereo|surround)$/.test(x)), m = w(midi), l = new Set(w(label));
  return m.length > 0 && m.filter((x) => l.has(x)).length >= Math.ceil(m.length * 0.6);
}
async function autoAudio() { // solo sin configuración guardada y con todo parado
  if (audioCfg || D.some((d) => d.playing) || !Midi.names.length) return; const devs = await outputs();
  for (const n of Midi.names) {
    const own = devs.filter((d) => sameGear(n, d.label)); if (!own.length || autoDone === n) continue; autoDone = n;
    if (await applyAudio({ out: own[0].deviceId, mode: 'quad', cue: '' }) === true) return status(`Audio de ${n}: master en 1-2 y audífonos en 3-4`);
    if (own[1] && await applyAudio({ out: own[0].deviceId, mode: 'device', cue: own[1].deviceId }) === true) return status(`Audio de ${n}: altavoces y audífonos listos. Compruébalos en Audio`);
    return status(`Sonido por ${n}. Elige los audífonos en Audio`);
  }
}
async function paintAudio(note) {
  const devs = await outputs(), c = audioNow; options($('#aout'), [['', 'Predeterminada del sistema'], ...devs.map((d) => [d.deviceId, d.label || 'Salida sin nombre'])], c.out);
  options($('#acue'), [['off', 'Sin audífonos'], ['quad', `Mismo aparato, canales 3-4${audioCh < 4 && !window.hzAudio ? ' (no disponible)' : ''}`], ...devs.filter((d) => d.deviceId !== c.out).map((d) => [`d:${d.deviceId}`, d.label || 'Salida sin nombre']), ['split', 'Cable divisor: izquierda master, derecha audífonos']], c.mode === 'device' ? `d:${c.cue}` : c.mode);
  $('#anote').textContent = note || { off: 'Elige dónde están tus audífonos. Si van enchufados al controlador, elige el controlador en Altavoces y canales 3-4 aquí.', quad: 'Listo. Pulsa Oír en un canal para escucharlo solo en los audífonos.', device: 'Listo. Pulsa Oír en un canal para escucharlo en los audífonos. Al ser otro aparato puede haber un pequeño retraso.', split: 'Listo. Hace falta un cable divisor estéreo a doble mono.' }[c.mode];
}
async function openAudio() {
  ctx.resume(); $('#audio').showModal();
  if (!(await outputs()).some((d) => d.label) && !/Electron/.test(navigator.userAgent)) { // el navegador oculta los nombres hasta dar permiso; no se graba nada
    try { (await navigator.mediaDevices.getUserMedia({ audio: true })).getTracks().forEach((t) => t.stop()); } catch { /* seguirá sin nombres */ }
  }
  paintAudio();
}
async function pickAudio() {
  const v = $('#acue').value, out = $('#aout').value, c = v.startsWith('d:') ? { out, mode: 'device', cue: v.slice(2) } : { out, mode: v, cue: '' }; if (c.mode === 'device' && c.cue === out) c.mode = 'off';
  const r = await applyAudio(c); audioCfg = audioNow; localStorage.setItem('hz404.audio', JSON.stringify(audioCfg)); paintAudio(r === true ? '' : r);
}
$('#aout').onchange = $('#acue').onchange = pickAudio; $('#tout').onclick = () => Engine.testTone('out');
$('#tcue').onclick = () => { if (audioNow.mode === 'off') $('#anote').textContent = 'Primero elige dónde están los audífonos.'; else Engine.testTone('cue'); };
const present = async (c) => { const ids = (await outputs()).map((d) => d.deviceId); return (!c.out || ids.includes(c.out)) && (c.mode !== 'device' || ids.includes(c.cue)); };
let changeT = 0;
function deviceChange() { clearTimeout(changeT); changeT = setTimeout(() => (audioBusy ? deviceChange() : devicesChanged()), 500); }
async function devicesChanged() {
  if (!(await present(audioNow))) { await applyAudio({ out: '', mode: 'off', cue: '' }); ctx.resume(); autoDone = ''; status('Se desconectó la tarjeta de sonido. Ahora suena por la salida del sistema'); }
  else if (audioCfg && JSON.stringify(audioCfg) !== JSON.stringify(audioNow) && await present(audioCfg)) { if (await applyAudio(audioCfg) === true) status('Tarjeta de sonido conectada de nuevo'); }
  else autoAudio(); if ($('#audio').open) paintAudio();
}
navigator.mediaDevices?.addEventListener('devicechange', deviceChange);
if (audioCfg) present(audioCfg).then((ok) => ok && applyAudio(audioCfg));

// ---------- Ensayo por audífonos ----------
const rehearsalTracks = new WeakSet();
const sandboxButton = $('#sandbox');
const rehearsalControls = ['xfader', 'master', 'sampvol', ...['A', 'B'].flatMap((n) =>
  ['gain', 'high', 'mid', 'low', 'filter', 'vol', 'fxamt'].map((k) => `${n}.${k}`))];
const sandboxLocked = '[data-btn=automix], [data-tab=video], [data-mix=video], #pack, #bnew, #bedit';
let sandboxNotice;
function sandboxNote(message) {
  const el = $('#sandbox-note'); el.textContent = message; el.hidden = !message;
  clearTimeout(sandboxNotice);
  if (message) sandboxNotice = setTimeout(() => { el.hidden = true; }, 6000);
}
function draftTrack(t, session) {
  if (!session.tracks.has(t.id)) {
    const draft = { ...t, cues: [...(t.cues || [])] };
    rehearsalTracks.add(draft); session.tracks.set(t.id, draft);
  }
  return session.tracks.get(t.id);
}
function paintLiveDecks() {
  for (const d of Object.values(Engine.decks)) {
    const el = $(`#live${d.name}`);
    $('.live-track', el).textContent = d.track?.title || 'Sin pista';
    $('.live-time', el).textContent = d.loaded ? fmt(d.pos / sr) : '—';
    $('progress', el).value = d.n ? d.pos / d.n : 0;
    el.classList.toggle('playing', d.playing);
  }
}
function sandboxBlock() {
  if (audioBusy || audioNow.mode === 'off') return 'Configura una salida de audífonos en Audio para abrir Sandbox.';
  if (auto.on || auto.busy) return 'Detén Automix para abrir Sandbox.';
  const live = Object.values(Engine.decks);
  if (vrec || Video.outputOpen || !$('.vmix').hidden || !$('[data-pane=video]').hidden || live.some((d) => d.playing && d.track?.video)) return 'Cierra la salida y los paneles de vídeo antes de abrir Sandbox.';
  if (live.some((d) => d.loading || d.scratching || d.preview || d.hold)) return 'Espera a que termine la carga o suelta el control del plato.';
  if (!live.some((d) => d.loaded)) return 'Carga una pista para abrir Sandbox.';
  return '';
}
function paintSandbox(active) {
  sandboxButton.classList.toggle('on', active);
  sandboxButton.setAttribute('aria-pressed', active);
  sandboxButton.textContent = active ? 'Salir de Sandbox' : 'Sandbox';
  $('#rehearsal').hidden = !active;
  const master = $('[data-knob=master]'), masterLabel = active ? 'Ensayo' : 'Master';
  $('span', master).textContent = masterLabel;
  master.setAttribute('aria-label', masterLabel);
  $$(sandboxLocked).forEach((el) => { el.disabled = active || (el.dataset.mix === 'video' && !Video.ok); });
  document.body.classList.toggle('rehearsing', active);
  D.forEach((d) => { held.delete(d.vu); paintDeck(d); });
  renderRows();
}
function leaveSandbox(message = '') {
  const session = sandbox;
  Engine.monitorRehearsal(false);
  sandbox = null;
  for (const [k, v] of session.values) controls[k].set(v, true);
  quant = session.quant;
  $('[data-btn=quant]').classList.toggle('on', quant);
  for (const d of Object.values(Engine.rehearsal)) { d.token++; clearTimeout(jogEnd[d.name]); }
  Engine.clearRehearsal();
  paintSandbox(false);
  status(''); sandboxNote(message);
}
sandboxButton.onclick = async () => {
  if (sandbox) return leaveSandbox();
  if (enteringSandbox) return;
  const reason = sandboxBlock();
  if (reason) return sandboxNote(reason);
  enteringSandbox = true; sandboxButton.disabled = true;
  try {
    await ctx.resume(); await Engine.ready;
    const live = Object.values(Engine.decks), tracksAtStart = live.map((d) => d.track);
    const snapshots = await Promise.all(live.map((d) => d.snapshot()));
    const reason = sandboxBlock();
    if (reason) return sandboxNote(reason);
    if (live.some((d, i) => d.track !== tracksAtStart[i] || (snapshots[i] && d.seq !== snapshots[i].seq))) return sandboxNote('Los platos cambiaron durante la preparación. Vuelve a abrir Sandbox.');
    const session = { tracks: new Map(), quant, values: rehearsalControls.map((k) => [k, controls[k].v]) };
    Engine.initRehearsal();
    live.forEach((d, i) => {
      const trial = Engine.rehearsal[d.name], snap = snapshots[i];
      trial.onend = () => { if (sandbox) paintDeck(decks[d.name]); };
      trial.clear();
      if (snap?.L) {
        trial.load(draftTrack(d.track, session), snap.L, snap.R);
        trial.seek(d.pos); trial.cue = d.cue;
      }
      Object.assign(trial, { pitch: d.pitch, range: d.range, sync: d.sync, synced: d.synced,
        loop: d.loop && { ...d.loop }, lastLoop: d.lastLoop && { ...d.lastLoop }, scratching: false });
      if (trial.loop) trial.send({ t: 'loop', ...trial.loop });
      trial.setKeylock(d.keylock);
      Object.assign(trial.fx.st, d.fx.st); trial.fx.apply();
      trial.play(d.playing);
    });
    sandbox = session;
    stopPrelisten();
    Engine.monitorRehearsal(true);
    for (const [k, v] of session.values) controls[k].set(v);
    for (const d of Object.values(Engine.rehearsal)) d.cueOn(false);
    paintLiveDecks(); paintSandbox(true); sandboxNote('');
  } catch (e) {
    if (sandbox) leaveSandbox();
    sandboxNote(`No se pudo abrir Sandbox. ${e.message}`);
  } finally { enteringSandbox = false; sandboxButton.disabled = false; }
};

// ---------- Dibujo ----------
const waves = $('#waves');
const waveStyle = $('#wave-style');
const savedWaveStyle = localStorage.getItem('hz404.waveStyle');
if ([...waveStyle.options].some((option) => option.value === savedWaveStyle)) waveStyle.value = savedWaveStyle;
waveStyle.onchange = () => localStorage.setItem('hz404.waveStyle', waveStyle.value);
const zoom = Number(localStorage.getItem('hz404.waveSeconds'));
let waveSeconds = zoom >= 2 && zoom <= 14 ? zoom : 6;
$('#wave-zoom').oninput = (e) => { waveSeconds = 16 - Number(e.target.value); localStorage.setItem('hz404.waveSeconds', waveSeconds); };
$('#wave-zoom').value = 16 - waveSeconds;
function fit(c) { const r = devicePixelRatio || 1, w = Math.round(c.clientWidth * r), h = Math.round(c.clientHeight * r); if (c.width !== w || c.height !== h) { c.width = w; c.height = h; return true; } return false; }
waves.onpointerdown = (e) => {
  const d = activeDeck(e.offsetY < waves.clientHeight / 2 ? 'A' : 'B'); if (!d.loaded || e.button) return; e.preventDefault(); waves.setPointerCapture(e.pointerId); waves.classList.add('grab'); d.scratch(true); let x = e.clientX;
  waves.onpointermove = (m) => { if (d !== activeDeck(d.name)) return; d.move((x - m.clientX) / waves.clientWidth * waveSeconds * sr * d.rate); x = m.clientX; };
  waves.onpointerup = waves.onpointercancel = () => { waves.onpointermove = null; waves.classList.remove('grab'); d.scratch(false); };
};
const TONES = {}, BAND_COLORS = ['#ca7367', '#eec977', '#94ded2'];
const waveRows = [], overviewPaint = new WeakMap();
let waveTheme = 0, gridColors;
const blend = (h, to, k) => `#${[1, 3, 5].map((i) => Math.round(parseInt(h.slice(i, i + 2), 16) * (1 - k) + parseInt(to.slice(i, i + 2), 16) * k).toString(16).padStart(2, '0')).join('')}`;
const lum = (h) => [1, 3, 5].reduce((n, i, k) => n + (parseInt(h.slice(i, i + 2), 16) / 255) ** 2.2 * [0.2126, 0.7152, 0.0722][k], 0);
// El texto es claro: los fondos se oscurecen y los realces se aclaran lo justo para que se lea.
const darkEnough = (h) => { while (lum(h) > 0.06) h = blend(h, '#000000', 0.08); return h; }, lightEnough = (h) => { while (lum(h) < 0.2) h = blend(h, '#ffffff', 0.08); return h; };
let ownColors = readSaved('hz404.colors', {}), theme = null; // { a, b, hot, bg }: lo que cambia sobre el tema
const HOT = '#f0c95a';
function paintTheme() {
  const o = ownColors, css = { ...theme.css, hot: HOT }, r = document.documentElement.style; COL.A = o.a ? lightEnough(o.a) : theme.a; COL.B = o.b ? lightEnough(o.b) : theme.b;
  if (o.hot) css.hot = lightEnough(o.hot); if (o.bg) { css.bg = darkEnough(o.bg); css.panel = blend(css.bg, '#ffffff', 0.06); css.well = blend(css.bg, '#000000', 0.3); }
  WELL.c = css.well; WELL.bg = css.bg; WELL.p = css.panel; Object.entries({ ...css, a: COL.A, b: COL.B }).forEach(([k, v]) => r.setProperty(`--${k}`, v));
  waveTheme++; gridColors = [blend(WELL.p, '#ffffff', 0.13), blend(WELL.p, '#ffffff', 0.4)];
  for (const n of ['A', 'B']) TONES[n] = [blend(COL[n], '#000000', 0.45), COL[n], blend(COL[n], '#ffffff', 0.78)]; D.forEach((d) => { d.overview = null; });
}
const shownColors = () => ({ a: COL.A, b: COL.B, hot: ownColors.hot ? lightEnough(ownColors.hot) : HOT, bg: WELL.bg });
function setColor(k, v) { ownColors[k] = v; keep('hz404.colors', ownColors); paintTheme(); }
function useTheme(t, own = {}) { theme = t; ownColors = own; keep('hz404.colors', own); paintTheme(); localStorage.setItem('hz404.theme', t.id); }
useTheme(Store.installed('theme').find((t) => t.id === localStorage.getItem('hz404.theme')) || Store.get('t.base'), ownColors);
function drawWaves() {
  const resized = fit(waves), W = waves.width, H = waves.height, mode = waveStyle.value;
  if (!W || !H) return;
  const g = waves.getContext('2d'), split = Math.floor(H / 2);
  D.forEach((d, row) => {
    const w = d.loaded ? d.track.wave : null, p = w ? Math.round(d.pos) : 0;
    const key = w ? [waveTheme, mode, waveSeconds, p, d.rate, d.track.first, d.track.bpm,
      d.loop?.s, d.loop?.e, d.track.cues?.join(',')].join('|') : waveTheme;
    const prev = waveRows[row];
    if (!resized && prev?.wave === w && prev.key === key) return;
    waveRows[row] = { wave: w, key };
    const y0 = row ? split : 0, hh = row ? H - split : split;
    g.clearRect(0, y0, W, hh);
    if (w) drawWaveLane(d, g, w, p, W, y0, hh, mode);
    g.fillStyle = WELL.bg; g.fillRect(0, row ? y0 : hh - 1, W, 1);
    g.fillStyle = '#f1ebe4'; g.fillRect(W / 2 - 1, y0, 2, hh);
    if (!row) { g.beginPath(); g.moveTo(W / 2 - 5, 0); g.lineTo(W / 2 + 5, 0); g.lineTo(W / 2, 6); g.fill(); }
  });
}
// La onda se pinta una vez en una tira del doble de ancho y luego solo se desplaza: gasta mucho menos que repintarla en cada fotograma.
const strips = new WeakMap();
function waveStrip(d, w, spp, p, W, hh, mode) {
  const need = Math.floor(p / spp - W / 2), key = [waveTheme, mode, spp, W, hh].join('|'), had = strips.get(d);
  if (had && had.w === w && had.key === key && need >= had.col && need + W + 1 <= had.col + had.c.width) return had;
  const c = had?.c || document.createElement('canvas'), col = need - Math.round(W / 4); if (c.width !== W * 2 || c.height !== hh) { c.width = W * 2; c.height = hh; } const g = c.getContext('2d'); g.clearRect(0, 0, c.width, hh);
  const bands = mode === 'beats' ? [['lo', 0.35]] : [['lo', 1], ['mi', 0.72], ['hi', 0.5]];
  bands.forEach(([k, s], i) => {
    const a = w[k], center = mode === 'spectrum' ? hh * (i + 0.5) / 3 : hh / 2; g.fillStyle = mode === 'spectrum' ? BAND_COLORS[i] : TONES[d.name][i]; g.beginPath();
    for (let x = 0; x < c.width; x++) {
      const c0 = Math.floor((col + x) * spp / HOP), c1 = Math.max(c0, Math.floor((col + x + 1) * spp / HOP) - 1); if (c0 < 0 || c0 >= a.length) continue;
      let m = 0; for (let q = c0; q <= c1; q++) m = Math.max(m, a[q] || 0);
      const h = m / 255 * s * hh * (mode === 'spectrum' ? 0.14 : 0.39); if (h > 0.4) g.rect(x, center - h, 1, h * 2);
    } g.fill();
  });
  const out = { w, key, col, c }; strips.set(d, out); return out;
}
function drawWaveLane(d, g, w, p, W, y0, hh, mode) {
  const spp = waveSeconds * sr * d.rate / W, x0 = W / 2, mid = y0 + hh / 2, X = (s) => x0 + (s - p) / spp;
  if (d.loop) { g.fillStyle = COL[d.name] + '33'; g.fillRect(X(d.loop.s), y0, (d.loop.e - d.loop.s) / spp, hh); }
  const b0 = Math.max(0, Math.ceil(d.beatPos(p - x0 * spp))), b1 = d.beatPos(Math.min(d.n, p + x0 * spp));
  for (let b = b0; b < b1; b++) {
    const downbeat = b % 4 === 0, x = X(d.track.first + b * d.beat);
    g.fillStyle = gridColors[Number(downbeat)]; g.fillRect(x, y0 + 2, 1, hh - 4);
    g.fillStyle = COL[d.name];
    g.fillRect(x, y0 + hh - (downbeat ? 9 : 5), downbeat ? 3 : 1, downbeat ? 7 : 3);
    if (mode === 'beats' && downbeat) {
      g.font = `${Math.max(10, Math.round(hh * 0.2))}px monospace`;
      g.fillText(String(b / 4 + 1), x + 5, mid + 3);
    }
  }
  const strip = waveStrip(d, w, spp, p, W, hh, mode); g.drawImage(strip.c, Math.round(strip.col - p / spp + x0), y0);
  (d.track.cues || []).forEach((c, i) => { if (c != null) { g.fillStyle = CUES[i]; g.fillRect(X(c), y0, 2, hh); g.fillRect(X(c), y0, 9, 9); } });
}

function drawOver(d) {
  const c = $('.over', d.el), resized = fit(c), W = c.width, H = c.height;
  if (!W || !H) return;
  const g = c.getContext('2d'), previous = overviewPaint.get(c), w = d.loaded ? d.track.wave : null;
  if (!w) {
    if (previous) { g.clearRect(0, 0, W, H); overviewPaint.delete(c); }
    return;
  }
  const x = Math.round(d.pos / d.n * W), key = [waveTheme, x, d.track.cues?.join(',')].join('|');
  const rebuild = !d.overview || d.overview.width !== W || d.overview.height !== H || d.overviewTheme !== waveTheme;
  if (!rebuild && !resized && previous?.bitmap === d.overview && previous.key === key) return;
  if (rebuild) {
    const o = d.overview = document.createElement('canvas'); o.width = W; o.height = H; const og = o.getContext('2d'), w = d.track.wave, n = w.lo.length;
    d.overviewTheme = waveTheme;
    ['lo', 'mi', 'hi'].forEach((k, i) => { og.fillStyle = TONES[d.name][i]; for (let x = 0; x < W; x++) { let s = 0, q = 0; for (let j = Math.floor(x * n / W); j < (x + 1) * n / W; j++) { s += w[k][j] || 0; q++; } const h = s / Math.max(1, q) / 255 * H * [1.3, 1, 0.8][i]; og.fillRect(x, H - h, 1, h); } });
  }
  overviewPaint.set(c, { bitmap: d.overview, key });
  g.clearRect(0, 0, W, H); g.drawImage(d.overview, 0, 0); g.fillStyle = '#1a161fa8'; g.fillRect(0, 0, x, H);
  (d.track.cues || []).forEach((q, i) => { if (q != null) { g.fillStyle = CUES[i]; g.fillRect(q / d.n * W, 0, 3, H / 3); } }); g.fillStyle = '#f1ebe4'; g.fillRect(x - 1, 0, 2, H);
}
const held = new Map();
// Medidores de cuadros: verde, amarillo cerca del tope y rojo al saturar. Los apagados se ven tenues.
function meter(c, an, vert) {
  const l = Math.max(Engine.level(an), (held.get(c) || 0) * 0.81); held.set(c, l); if (!c.clientWidth) return l; fit(c);
  const W = c.width, H = c.height, long = vert ? H : W, r = devicePixelRatio || 1, gap = Math.max(1, Math.round(2 * r)), n = Math.max(6, Math.round((long + gap) / ((vert ? Math.min(W, 9 * r) : 9 * r) + gap))), size = (long + gap) / n - gap;
  const k = clamp(1 + 20 * Math.log10(l + 1e-5) / 42, 0, 1), on = Math.round(k * n), key = `${on}|${n}|${W}|${H}|${waveTheme}`; if (c.lit === key) return l; c.lit = key; const g = c.getContext('2d'); g.clearRect(0, 0, W, H);
  for (let i = 0; i < n; i++) { g.globalAlpha = i < on ? 1 : 0.16; g.fillStyle = i >= n - 1 ? '#e8505b' : i >= n * 0.8 ? '#f0c95a' : '#a8d46f'; const a = Math.round(i * (size + gap)), b = Math.round(i * (size + gap) + size); vert ? g.fillRect(0, H - b, W, b - a) : g.fillRect(a, 0, b - a, H); }
  g.globalAlpha = 1; return l;
}
const videoMixer = $('.vmix'), videoPane = $('[data-pane=video]'), masterMeter = $('#mvu'), clock = $('#clock');
const monitors = [$('#monA'), $('#monB'), $('#monO')];
let nextFrame = 0, nextMeter = 0, nextText = 0, nextClock = 0;
function engineTick() {
  for (const pair of sandbox ? [Engine.decks, Engine.rehearsal] : [Engine.decks]) {
    if (pair.A.node) { pair.A.follow(pair.B); pair.B.follow(pair.A); }
  }
  autoTick();
}
function updateDeckText(d) {
  if (!d.loaded) return;
  const p = d.pos;
  const values = { '.time': `${fmt(p / sr)} / −${fmt((d.n - p) / sr)}`, '.bpm': d.bpm.toFixed(1),
    '.pct': `${((d.rate - 1) * 100).toFixed(1).replace('.', ',')} %` };
  for (const [selector, value] of Object.entries(values)) {
    const el = $(selector, d.el); if (el.textContent !== value) el.textContent = value;
  }
  if (d.sync) d.pf.set(0.5 + clamp(d.rate - 1, -d.range, d.range) / d.range / 2, true);
  if (!d.loop && $('[data-loop].on', d.el)) paintDeck(d);
}
function frame(now) {
  requestAnimationFrame(frame);
  if (now + 0.5 < nextFrame) return;
  nextFrame = Math.max(now, nextFrame + 1000 / 60);
  const show = !document.hidden, mon = show && !videoMixer.hidden;
  const videoActive = Video.ok && (mon || (show && !videoPane.hidden) || Video.outputOpen || vrec);
  const readMeters = (show || videoActive) && now + 0.5 >= nextMeter;
  if (readMeters) {
    nextMeter = Math.max(now, nextMeter + 1000 / 30);
    for (const d of D) d.lv = show ? meter(d.vu, d.an, true) : Engine.level(d.an);
    if (show) meter(masterMeter, Engine.masterAn, false);
  }
  if (Video.ok && (videoActive || Video.st.active)) {
    Video.st.active = videoActive; Video.render(decks, xf.v, COL, sr);
    if (mon && readMeters) { Video.monitors(...monitors); vxf.set(Video.st.link ? xf.v : Video.st.x, true); }
  }
  if (!show) return;
  drawWaves();
  for (const d of D) { drawOver(d); drawJog(d); }
  if (now >= nextText) {
    nextText = now + 70; D.forEach(updateDeckText);
    if (sandbox) paintLiveDecks();
  }
  if (now >= nextClock) {
    nextClock = now + 500;
    clock.textContent = recAt ? `Grabando ${fmt((Date.now() - recAt) / 1000)}` : new Date().toLocaleTimeString('es', { hour: '2-digit', minute: '2-digit' });
  }
}
setInterval(engineTick, 16); requestAnimationFrame(frame);

// ---------- Pestañas, vídeo y tienda ----------
var vrec = false;
function showTab(n) { if (sandbox && n === 'video') return; $$('[data-tab]').forEach((b) => b.classList.toggle('on', b.dataset.tab === n)); $$('[data-pane]').forEach((p) => { p.hidden = p.dataset.pane !== n; }); if (n === 'store') paintStore(); if (n === 'youtube') paintYoutubeResults(); }
$$('[data-tab]').forEach((b) => { b.onclick = () => b.dataset.tab === 'youtube' ? openYoutubePane() : showTab(b.dataset.tab); });
const options = (sel, list, val) => { sel.replaceChildren(...list.map(([v, t]) => new Option(t, v, false, v === val))); };
function paintVideo() {
  if (!Video.ok) { $('#screen').textContent = 'Este equipo no ofrece WebGL, así que el vídeo no está disponible.'; return; }
  const { st } = Video, vis = Store.installed('visual').map((v) => [v.id, v.name]);
  for (const n of ['A', 'B']) { if (!vis.some(([v]) => v === st.visual[n])) st.visual[n] = n === 'A' ? 'v.swell' : 'v.orbit'; options($(`#vis${n}`), vis, st.visual[n]); }
  const list = Store.installed('videofx'); for (const id of [...st.fx.keys()]) if (!list.some((f) => f.id === id)) st.fx.delete(id);
  $('#vfx').replaceChildren(...list.map((f) => {
    const s = st.fx.get(f.id) || { on: false, amt: 0.5 }; st.fx.set(f.id, s);
    const el = document.createElement('div'), b = document.createElement('button'), k = document.createElement('div'); el.className = 'vf1'; b.textContent = f.name; b.title = f.desc; b.classList.toggle('on', s.on); el.append(b, k);
    button(b, `v.${f.id}`, () => { s.on = !s.on; b.classList.toggle('on', s.on); }); const c = knob(k, `v.${f.id}.amt`, { v: 0.5, label: '', on: (v) => { s.amt = v; } }); c.set(st.fx.get(f.id).amt); k.setAttribute('aria-label', `Cantidad de ${f.name}`); return el;
  })); Midi.repaint(); paintDeckFx();
}
if (Video.ok) {
  $('#screen').append(Video.canvas); for (const n of ['A', 'B']) $(`#vis${n}`).onchange = (e) => { Video.st.visual[n] = e.target.value; e.target.blur(); };
  options($('#trans'), Object.entries(Video.TRANS).map(([k, [t]]) => [k, t]), 'fade'); $('#trans').onchange = (e) => { Video.st.trans = e.target.value; e.target.blur(); };
  $('#vout').onclick = () => { if (!Video.output()) status('El navegador bloqueó la ventana de salida'); };
  $('#vrec').onclick = (e) => { if (!vrec && recAt) return status('Detén primero la grabación de audio'); vrec = Engine.record(vrec ? null : Video.stream()); recAt = vrec ? Date.now() : 0; e.target.textContent = vrec ? 'Detener' : 'Grabar vídeo'; e.target.classList.toggle('on', vrec); };
}
// Mezclador de vídeo: comparte sitio con el de audio
let vxf = null;
function mixTab(n) { $$('[data-mix]').forEach((b) => b.classList.toggle('on', b.dataset.mix === n)); $('.strips').hidden = n !== 'audio'; $('.vmix').hidden = n !== 'video'; }
$$('[data-mix]').forEach((b) => { b.onclick = () => mixTab(b.dataset.mix); });
const vlink = (on) => { Video.st.link = on; $('#vlink').classList.toggle('on', on); $('#vlink').textContent = on ? 'Unido' : 'Libre'; };
if (Video.ok) {
  for (const n of ['A', 'B']) {
    const el = $(`.vd[data-v=${n}]`), s = document.createElement('select'), b = document.createElement('button'), k = document.createElement('div'), f = Video.st.deck[n]; el.append(s, b, k); s.setAttribute('aria-label', `Efecto de vídeo ${n}`); b.textContent = 'Efecto';
    const turn = (on) => { f.on = on; b.classList.toggle('on', on); b.textContent = on ? 'Quitar' : 'Efecto'; }; s.onchange = () => { f.id = s.value; turn(true); s.blur(); }; button(b, `v${n}.on`, () => turn(!f.on)); // elegir un efecto ya lo enciende
    knob(k, `v${n}.amt`, { v: 0.6, label: '', on: (v) => { f.amt = v; } }); k.setAttribute('aria-label', `Cantidad de efecto de vídeo ${n}`);
  }
  vxf = fader($('#vxf'), 'vxf', { v: 0.5, axis: 'x', label: 'Crossfader de vídeo', on: (v) => { Video.st.x = v; Video.st.go = null; vlink(false); } }); vlink(true);
  button($('#vlink'), 'vlink', () => { Video.st.x = xf.v; vlink(!Video.st.link); });
  button($('#vgo'), 'vgo', () => { const a = Video.st.link ? xf.v : Video.st.x; vlink(false); Video.st.x = a; Video.st.go = { t: performance.now(), a, b: a > 0.5 ? 0 : 1 }; });
  const tr = $('#mtrans'); options(tr, Object.entries(Video.TRANS).map(([k, [t]]) => [k, t]), 'fade'); tr.onchange = () => { Video.st.trans = $('#trans').value = tr.value; tr.blur(); };
  $('#trans').addEventListener('change', () => { tr.value = Video.st.trans; }); paintDeckFx();
} else $('[data-mix=video]').disabled = true;
function paintDeckFx() { const l = Store.installed('videofx').map((f) => [f.id, f.name]); for (const n of ['A', 'B']) { const f = Video.st.deck[n]; if (!l.some(([i]) => i === f.id)) { f.id = 'mirror'; } const s = $(`.vd[data-v=${n}] select`); if (s) options(s, l, f.id); } }
$('#pack').onchange = (e) => { usePack(packById(e.target.value)); e.target.blur(); };
const KINDS = { all: 'Todo', videofx: 'Efectos de vídeo', visual: 'Visuales', samples: 'Sonidos', theme: 'Temas' }; let cat = 'all';
function paintStore() {
  $('#cats').replaceChildren(...Object.entries(KINDS).map(([k, t]) => { const b = document.createElement('button'); b.textContent = t; b.classList.toggle('on', k === cat); b.onclick = () => { cat = k; paintStore(); }; return b; }));
  const theme = localStorage.getItem('hz404.theme');
  $('#cards').replaceChildren(...Store.items.filter((i) => cat === 'all' || i.kind === cat).sort((a, b) => !!a.base - !!b.base).map((i) => {
    const el = document.createElement('article'), c = document.createElement('canvas'), h = document.createElement('h2'), p = document.createElement('p'), act = document.createElement('div'), s = document.createElement('span'); el.className = 'card'; act.className = 'act';
    c.width = 160; c.height = 116; const g = c.getContext('2d'); h.textContent = i.name; p.textContent = i.desc; s.textContent = KINDS[i.kind];
    if (i.kind === 'theme') { [i.css.bg, i.css.panel, i.a, i.b].forEach((x, j) => { g.fillStyle = x; g.fillRect(j * 40, 0, 40, 116); }); }
    else if (i.kind === 'samples') { i.pads.forEach((_, j) => { g.fillStyle = CUES[j]; g.fillRect((j % 4) * 40 + 3, (j >> 2) * 58 + 3, 34, 52); }); }
    else if (Video.ok) Video.thumb(i, c, COL);
    const add = (t, fn, cls) => { const b = document.createElement('button'); b.textContent = t; b.className = cls || ''; b.onclick = fn; act.append(b); }; act.append(s);
    if (i.kind === 'samples') add('Escuchar', () => { ctx.resume(); Engine.usePads(i.pads); [0, 1, 4, 5].forEach((n, j) => setTimeout(() => Engine.pad(n), j * 260)); setTimeout(() => usePack(pack), 1000); });
    const has = Store.has(i);
    if (has && i.kind === 'theme' && theme !== i.id) add('Usar', () => { useTheme(i); paintStore(); });
    if (!i.base) add(has ? 'Quitar' : 'Instalar', () => { Store.toggle(i); status(`${i.name}: ${Store.has(i) ? 'instalado' : 'quitado'}`); paintStore(); }, has ? '' : 'primary'); else { const x = document.createElement('span'); x.textContent = 'Incluido'; x.style.margin = 0; act.append(x); }
    el.append(c, h, p, act); return el;
  }));
}
Store.onchange((i) => {
  const on = Store.has(i);
  if (i.kind === 'theme') { if (on) useTheme(i); else if (localStorage.getItem('hz404.theme') === i.id) useTheme(Store.get('t.base')); }
  else if (i.kind === 'samples') { if (on) usePack(i); else if (localStorage.getItem('hz404.pack') === i.id) usePack(Store.get('s.base')); else paintPacks(); } else paintVideo();
});
paintVideo(); initSampler(); initBrowser();

// ---------- Arranque ----------
const DEMO = [['d1', 'Marea de neón'], ['d2', 'Túnel nueve'], ['d3', 'Patio con luces']].map(([demo, title]) => ({ id: `demo:${demo}`, demo, title, artist: 'Demo de 404 Hz', cues: [] }));
(async () => {
  let saved = []; try { saved = (await Library.all()).map(SR_FIX); } catch (e) { console.error(e); status('La biblioteca no se podrá guardar en este navegador'); }
  tracks = [...DEMO.map((d) => saved.find((s) => s.id === d.id) || d), ...saved.filter((s) => !s.demo)]; renderRows();
  try { await Engine.ready; } catch (e) { return status(`El audio no arrancó: ${e.message}`); }
  document.body.dataset.ready = 1; // se puede usar ya; lo que falte por analizar sigue por detrás
  for (const t of [...tracks]) if (!t.wave || t.stale) { status(`Analizando ${t.title}…`); try { await analyze(t); } catch (e) { console.error(e); } renderRows(); }
  status(''); document.body.dataset.analyzed = 1;
})();
