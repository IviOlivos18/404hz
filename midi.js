// Controladores MIDI: perfiles por modelo, aprendizaje, jogs relativos, faders de 14 bits y luces.
// Clave de cada control: "estado:dato" en hexadecimal (nota 9x o CC Bx). Destinos: ids de la interfaz,
// más A.jog (plato), A.bend (borde), A.touch (tacto) y browse (encoder de biblioteca).
const Midi = (() => {
  const hex = (n) => n.toString(16).toUpperCase().padStart(2, '0');
  function pioneer(eightLoads) {
    const m = { 'B6:1F': 'xfader', 'B6:17': 'A.filter', 'B6:18': 'B.filter', 'B6:0C': 'cuemix' };
    if (eightLoads) Object.assign(m, { 'B6:40': 'browse', '96:46': 'A.load', '96:47': 'B.load' });
    ['A', 'B'].forEach((d, c) => {
      const n = `9${c}:`, b = `B${c}:`, p = c ? '99:' : '97:';
      Object.assign(m, { [n + '0B']: `${d}.play`, [n + '0C']: `${d}.cue`, [n + '58']: `${d}.sync`, [n + '54']: `${d}.pfl`, [n + '36']: `${d}.touch`, [b + '22']: `${d}.jog`, [b + '23']: `${d}.jog`, [b + '21']: `${d}.bend`,
        [b + '00']: `${d}.pitch`, [b + '13']: `${d}.vol`, [b + '04']: `${d}.gain`, [b + '07']: `${d}.high`, [b + '0B']: `${d}.mid`, [b + '0F']: `${d}.low` });
      for (let i = 0; i < 8; i++) m[p + hex(i)] = `${d}.hc${i + 1}`; if (eightLoads) m[p + '64'] = `${d}.loop4`;
    });
    return m;
  }
  function hercules(mids) {
    const m = { 'B0:00': 'xfader', 'B0:01': 'browse' };
    ['A', 'B'].forEach((d, c) => {
      const n = `9${c + 1}:`, b = `B${c + 1}:`, p = `9${c + 6}:`;
      Object.assign(m, { [n + '07']: `${d}.play`, [n + '06']: `${d}.cue`, [n + '05']: `${d}.sync`, [n + '0C']: `${d}.pfl`, [n + '0D']: `${d}.load`, [n + '08']: `${d}.touch`, [b + '0A']: `${d}.jog`, [b + '09']: `${d}.bend`,
        [b + '00']: `${d}.vol`, [b + '05']: `${d}.gain`, [b + '08']: `${d}.pitch`, [b + '02']: `${d}.low`, [b + '04']: `${d}.high`, [b + '01']: `${d}.filter` });
      if (mids) m[b + '03'] = `${d}.mid`; else m[n + '09'] = `${d}.loop4`; for (let i = 0; i < (mids ? 8 : 4); i++) m[p + hex(i)] = `${d}.hc${i + 1}`;
    });
    return m;
  }
  // Behringer CMD Studio 2A: canal 4, plato B desplazado 0x30. Los destinos con ":" son acciones con estado (ver app.js).
  function studio2a() {
    const m = { 'B3:20': 'xfader', 'B3:21': 'cuevol', 'B3:2F': 'master', '93:22': '*:vinyl', '93:23': '*:mode', '93:24': '*:up', '93:25': '*:down', '93:26': '*:tab', '93:27': '*:down' };
    ['A', 'B'].forEach((d, i) => {
      const N = (n, id) => { m[`93:${hex(n + i * 0x30)}`] = id; }, C = (n, id) => { m[`B3:${hex(n + i * 0x30)}`] = id; };
      N(0x01, `${d}.cue`); N(0x02, `${d}.play`); N(0x04, `${d}:sync`); N(0x06, `${d}:bendDown`); N(0x07, `${d}:bendUp`); N(0x08, `${d}:loops`); N(0x09, `${d}:effects`); N(0x16, `${d}.pfl`); N(0x17, `${d}.load`);
      [0x0a, 0x0b, 0x0c, 0x0d].forEach((n, k) => N(n, `${d}:b${k + 1}`)); [0x0e, 0x0f, 0x11, 0x12].forEach((n, k) => N(n, `pad${k + 1}`));
      C(0x03, `${d}.jog`); C(0x05, `${d}:knob`); C(0x13, `${d}.high`); C(0x14, `${d}.mid`); C(0x15, `${d}.low`); C(0x18, `${d}.vol`);
    });
    return m;
  }
  // Valores de luz: 0 apagada, 1 fija, 2 parpadeo propio del aparato.
  function studioLeds(st, api) {
    const t = performance.now(), l = { '93:22': +st.vinyl, '93:23': +st.mode, '93:25': 1, '93:26': 1 };
    ['A', 'B'].forEach((d, i) => {
      const k = (n) => `93:${hex(n + i * 0x30)}`, s = api.deck(d); l[k(1)] = 1; l[k(2)] = s.playing ? 1 : 2; l[k(0x16)] = +s.pfl;
      l[k(8)] = +!st.fx[d]; l[k(9)] = st.fx[d] ? Math.floor(t / (s.fx ? 150 : 400)) % 2 : 0;
    });
    return l;
  }
  const PROFILES = [
    { re: /Studio 2A/i, map: studio2a(), enc: 64, ticks: 128, vinyl: true, leds: studioLeds, starts: true },
    { re: /DDJ-?(400|FLX4)/i, map: pioneer(true), enc: 64, ticks: 720 }, { re: /DDJ-?200/i, map: pioneer(false), enc: 64, ticks: 128 },
    { re: /Inpulse 200/i, map: hercules(false), enc: 2, ticks: 248, inv: ['A.pitch', 'B.pitch'] }, { re: /Inpulse 300/i, map: hercules(true), enc: 2, ticks: 248, inv: ['A.pitch', 'B.pitch'] },
  ];
  const KEY = 'hz404.midi2', saved = JSON.parse(localStorage.getItem(KEY) || '{}'); // { nombre: { map, inv, enc } }
  const store = () => localStorage.setItem(KEY, JSON.stringify(saved)), mine = (n) => (saved[n] ||= { map: {}, inv: [], enc: {} });
  let access = null, api = null, learn = null; const devs = new Map(), state = {};

  function profile(name) { const p = PROFILES.find((x) => x.re.test(name)), u = saved[name]; return { map: { ...p?.map, ...u?.map }, inv: new Set([...(p?.inv || []), ...(u?.inv || [])]), enc: p?.enc, uenc: u?.enc || {}, ticks: u?.ticks || p?.ticks || 300, vinyl: p?.vinyl, ledsOf: p?.leds, starts: p?.starts, known: !!p || Object.keys(u?.map || {}).length > 8 }; }
  function connect() {
    const seen = new Set();
    access.inputs.forEach((i) => {
      if (/through/i.test(i.name) || i.state === 'disconnected') return; seen.add(i.id); if (devs.has(i.id)) return;
      const d = { name: i.name, ...profile(i.name), out: [...access.outputs.values()].find((o) => o.name === i.name), hi: {}, lsb: {}, leds: {}, taken: {}, st: { vinyl: false, mode: false, fx: { A: false, B: false } } }; devs.set(i.id, d);
      i.onmidimessage = (e) => message(d, e.data); api.status(d.known ? `${i.name} conectado, perfil listo` : `${i.name} conectado. Pulsa Controlador y abre el asistente`); if (d.starts) api.start(d.name);
    });
    for (const [id, d] of devs) if (!seen.has(id)) { devs.delete(id); api.status(`${d.name} desconectado`); }
    api.changed?.();
  }
  async function init(a) {
    api = a; if (access) return; if (!navigator.requestMIDIAccess) throw new Error('este navegador no admite MIDI');
    access = await navigator.requestMIDIAccess(); localStorage.setItem('hz404.midiOn', '1'); connect(); access.onstatechange = connect; setInterval(lights, 60);
  }
  // Relativo: 64 = centro en 64; 2 = complemento a dos (1 adelante, 127 atrás).
  // Si no se conoce la codificación, se deduce de los primeros valores.
  const guess = (l) => (l.every((x) => Math.abs(x - 64) < 32) ? 64 : 2);
  function encoding(d, key, v) {
    const e = d.uenc[key]; if (e) return e; if (d.enc) return d.enc;
    const l = ((d.auto ||= {})[key] ||= []); if (l.length < 12) l.push(v); return guess(l);
  }
  const rel = (enc, v) => (enc === 64 ? v - 64 : v > 63 ? v - 128 : v);
  function message(d, [s, n, v = 0]) {
    const type = s & 0xf0;
    if (type === 0xe0) { const k = `${hex(s)}:00`; return learn ? teach(d, k, true, v > 63, v, s, 0) : d.map[k] && absolute(d, k, d.map[k], (v * 128 + n) / 16383); } // fader por pitch bend
    if (![0x80, 0x90, 0xb0].includes(type)) return;
    const cc = type === 0xb0, key = `${hex(cc ? s : 0x90 | (s & 15))}:${hex(n)}`, down = cc ? v > 63 : type === 0x90 && v > 0;
    if (learn) return teach(d, key, cc, down, v, s, n);
    let id = d.map[key];
    if (!id && cc && n >= 32 && n < 64) { // byte fino de un control de 14 bits
      const k = `${hex(s)}:${hex(n - 32)}`; if (!d.map[k] || d.hi[k] == null) return; d.lsb[k] = true; return absolute(d, k, d.map[k], (d.hi[k] * 128 + v) / 16383);
    }
    if (!id) return; const x = id.match(/^([AB*]):(\w+)$/); if (x) return api.action(x[1], x[2], cc ? Math.sign(rel(encoding(d, key, v), v)) : down, d.st);
    const m = id.match(/^([AB])\.(jog|bend|touch|load)$/);
    if (id === 'browse') { const r = rel(d.uenc[key] || (d.enc ? 2 : encoding(d, key, v)), v); if (r) api.browse(Math.sign(r)); return; }
    if (m) {
      if (m[2] === 'touch') { d.hasTouch = true; api.touch(m[1], down); } else if (m[2] === 'load') { if (down) api.load(m[1]); }
      else if (d.vinyl) api.vinylJog(m[1], Math.sign(rel(encoding(d, key, v), v)) / d.ticks, d.st.vinyl);
      else api.jog(m[1], rel(encoding(d, key, v), v) / d.ticks, m[2] === 'bend'); return;
    }
    const c = api.controls[id]; if (!c) return;
    if (c.set) { if (!cc) return; d.hi[key] = v; if (!d.lsb[key]) absolute(d, key, id, v / 127); } else if (down) c.down(); else c.up?.();
  }
  // Toma suave: si la pantalla cambió el valor, el mando no actúa hasta alcanzarlo.
  function absolute(d, key, id, v) {
    const c = api.controls[id], t = d.taken[key]; if (!c?.set) return; if (d.inv.has(id)) v = 1 - v;
    if (t && Math.abs(c.v - t.set) > 0.02 && Math.abs(v - c.v) > 0.05 && (t.raw - c.v) * (v - c.v) > 0) { t.raw = v; return; }
    c.set(v); d.taken[key] = { set: c.v, raw: v };
  }
  // Asistente: ignora mandos ya usados y roces; exige un movimiento claro antes de aceptar.
  function wizard(d, key, cc, down, v, s, n) {
    const { id, used, seen } = learn, u = mine(d.name), fine = cc && (s & 0xf0) === 0xb0 && n >= 32 && n < 64 ? `${hex(s)}:${hex(n - 32)}` : null;
    if (!id || used.has(key) || (fine && (used.has(fine) || seen[fine]))) return;
    const take = (k, to) => { used.add(k); u.map[k] = to; learn.dev = d.name; }, done = () => { store(); refresh(); learn.id = null; api.learned(true); };
    if (/\.jog$/.test(id)) { if (cc) { (seen[key] ||= []).push(v); api.progress(); } else if (down) { take(key, id.replace('jog', 'touch')); api.progress(); } return; }
    if (id === 'browse' || api.controls[id]?.set) {
      if (!cc) return; const l = (seen[key] ||= []); l.push(v); if (l.length < 4) return;
      if (id === 'browse') u.enc[key] = guess(l); else if (Math.max(...l) - Math.min(...l) < 8) return;
      take(key, id); return done();
    }
    if (down) { take(key, id); done(); }
  }
  // Cierra el paso del jog: se ha pedido una vuelta completa, así que la suma da su resolución.
  function endJog() {
    const id = learn.id, best = Object.entries(learn.seen).sort((a, b) => b[1].length - a[1].length)[0]; if (!best || best[1].length < 6) return false;
    const d = [...devs.values()].find((x) => x.name === learn.dev) || [...devs.values()][0], u = mine(d.name), [key, l] = best;
    u.enc[key] = guess(l); u.map[key] = id; learn.used.add(key); const t = Math.abs(l.reduce((a, v) => a + rel(u.enc[key], v), 0)); if (t > 20) u.ticks = t; store(); refresh(); return true;
  }
  // Lee un mapa .midi.xml de Mixxx y se queda con los mandos que existen aquí.
  function parseMap(text) {
    const doc = new DOMParser().parseFromString(text, 'text/xml'); if (doc.querySelector('parsererror') || !doc.querySelector('controller')) throw new Error('no es un mapa .midi.xml válido');
    const map = {}, inv = new Set(), used = new Set(), pads = { A: [], B: [] }, KEYS = [
      [/^play(_?pause)?$/, 'play'], [/^cue(_default|default)?$/, 'cue'], [/^(sync(_?enabled|pressed)?|beatsync)$/, 'sync'], [/^(pfl|headphone(cue)?)$/, 'pfl'],
      [/^(volume|deckfader)(msb)?$/, 'vol'], [/^(pregain|gain|gainknob)$/, 'gain'], [/^(rate|pitch|(tempo|pitch|rate)_?(slider|fader)?(msb|highvalue)?)$/, 'pitch'], [/^load(selectedtrack|track)?$/, 'load'],
      [/^beatloop_4_(activate|toggle)$/, 'loop4'], [/^(wheel|jog|platter)_?touch$/, 'touch'], [/^((jog|wheel|platter|scratch)_?(wheel|turn|move)?|jogplattertick)$/, 'jog'], [/^(bend_?wheel|jogringtick)$/, 'bend'],
      [/^(filterlow|bass)$/, 'low'], [/^(filtermid|mid)$/, 'mid'], [/^(filterhigh|treble)$/, 'high'], [/^(filter(knob)?|quickeffectknob|super1)$/, 'filter']];
    for (const c of doc.querySelectorAll('controls > control')) {
      const t = (n) => c.querySelector(`:scope > ${n}`)?.textContent.trim() || '', st = parseInt(t('status')), no = parseInt(t('midino')), g = t('group'), raw = t('key'), path = raw.toLowerCase().split('.'), part = path.length > 1 && /^input(msb)?$/.test(path.at(-1)) ? path.at(-2) : path.at(-1), key = part.replace(/\[\d+\]$/, '').replace(/button$/, ''), idx = +part.match(/\[(\d+)\]$/)?.[1], opt = (n) => !!c.querySelector(`options > ${n}`);
      const type = st & 0xf0; if (![0x90, 0xb0, 0xe0].includes(type) || /shift/i.test(raw + t('description')) || opt('fourteen-bit-lsb') || /(lsb|lowvalue)$/.test(key)) continue;
      const ch = g.match(/\[Channel([12])\]/), D = ch && 'AB'[ch[1] - 1]; let id = null, h;
      if (/^\[Master\]$/.test(g) && /^crossfader(msb)?$/.test(key)) id = 'xfader';
      else if (/^\[(Playlist|Library)\]$/.test(g) && /^(select(track)?knob|movevertical|browse(knob|encoder)?|knob|rotaryselector)$/.test(key)) id = 'browse';
      else if (/^\[Master\]$/.test(g) && type === 0xb0 && /^head_?(mix|gain|volume)$/.test(key)) id = /mix/.test(key) ? 'cuemix' : 'cuevol';
      else if (D && /EqualizerRack/.test(g) && /^parameter[123]$/.test(key)) id = `${D}.${['low', 'mid', 'high'][key.at(-1) - 1]}`;
      else if (D && key === 'eqknob' && idx) id = [, `${D}.low`, `${D}.mid`, `${D}.high`][idx];
      else if (D && (h = key.match(/^hotcue_([1-8])_activate$/))) id = `${D}.hc${h[1]}`;
      else if (D && type === 0x90 && /^(padpress|hotcue(s|buttons?|nactivate)?)$/.test(key)) { pads[D].push([st, no]); continue; }
      else if (D) { const m = KEYS.find(([re]) => re.test(key)); if (m) id = `${D}.${m[1]}`; }
      if (!id) continue; const cont = /\.(vol|gain|pitch|low|mid|high|filter|jog|bend)$|^(xfader|browse|cuemix|cuevol)$/.test(id); if (cont !== (type !== 0x90)) continue; if (used.has(id) && !/jog|touch/.test(id)) continue;
      const k = `${hex(st)}:${type === 0xe0 ? '00' : hex(no)}`; if (type === 0xb0 && no >= 32 && no < 64 && map[`${hex(st)}:${hex(no - 32)}`] === id) continue; // byte fino
      if (map[k]) continue; map[k] = id; used.add(id); const flip = opt('invert'); if (/\.pitch$/.test(id) ? !flip && !opt('script-binding') : flip) inv.add(id);
    }
    for (const D in pads) if (pads[D].length) { const [st] = pads[D][0], base = Math.min(...pads[D].filter((x) => x[0] === st).map((x) => x[1])); for (const [s, n] of pads[D]) if (s === st && n - base < 8) map[`${hex(s)}:${hex(n)}`] ||= `${D}.hc${n - base + 1}`; }
    for (const [k, id] of Object.entries(map)) { const n = parseInt(k.slice(3), 16); if (k[0] === 'B' && n >= 32 && n < 64 && map[`${k.slice(0, 3)}${hex(n - 32)}`] === id) delete map[k]; }
    return { map, inv: [...inv], enc: {}, name: doc.querySelector('info > name')?.textContent.trim() || 'mapa' };
  }
  function install(p, name) { const u = mine(name); u.map = { ...u.map, ...p.map }; u.inv = [...new Set([...u.inv, ...(p.inv || [])])]; u.enc = { ...u.enc, ...p.enc }; if (p.ticks) u.ticks = p.ticks; store(); refresh(); return Object.keys(p.map).length; }
  function teach(d, key, cc, down, v, s, n) {
    if (learn.wiz) return wizard(d, key, cc, down, v, s, n);
    if (!learn.id || !(cc || down)) return; let id = learn.id; const u = mine(d.name), jog = /\.jog$/.test(id);
    if (jog && cc) { // junta algunos giros para deducir la codificación
      const l = (learn.seen[key] ||= []); l.push(v); if (l.length < 6) return; u.enc[key] = l.every((x) => Math.abs(x - 64) < 32) ? 64 : 2;
    } else if (jog) id = id.replace('jog', 'touch');
    else if (cc && n >= 32 && n < 64 && u.map[`${hex(s)}:${hex(n - 32)}`] === learn.last) return; // byte fino del mismo mando
    if (cc && api.controls[id]?.down && v < 64) return;
    u.map[key] = id; store(); Object.assign(d, profile(d.name)); api.status(`${id} asignado en ${d.name}`); if (!(jog && !cc)) { learn.last = id; learn.id = null; api.learned(); }
  }
  // Las luces copian el estado de los botones en pantalla.
  function lights() {
    for (const d of devs.values()) if (d.out && d.ledsOf) {
      for (const [k, v] of Object.entries(d.ledsOf(d.st, api))) if (d.leds[k] !== v) { d.leds[k] = v; d.out.send([parseInt(k.slice(0, 2), 16), parseInt(k.slice(3), 16), v]); }
    } else if (d.out) for (const [k, id] of Object.entries(d.map)) {
      if (k[0] !== '9') continue; const el = state[id] ||= document.querySelector(`[data-id="${id}"]`); if (!el) continue;
      const on = el.classList.contains('on') || el.classList.contains('set'); if (d.leds[k] !== on) { d.leds[k] = on; d.out.send([parseInt(k.slice(0, 2), 16), parseInt(k.slice(3), 16), on ? 127 : 0]); }
    }
  }
  return {
    init, parseMap, install, endJog, saved: (n) => saved[n], reset(n) { delete saved[n]; store(); refresh(); },
    wizard(on) { learn = { id: null, seen: {}, used: new Set(), wiz: on }; }, get touched() { return learn?.id && (Object.values(learn.seen).some((l) => l.length > 5)); }, learn(on) { learn = on ? { id: null, seen: {} } : null; }, pick(id) { if (learn) { learn.id = id; learn.seen = {}; } }, forget(id) { for (const n in saved) for (const k in saved[n].map) if (saved[n].map[k] === id) delete saved[n].map[k]; store(); refresh(); },
    invert(id) { for (const d of devs.values()) { const u = mine(d.name); d.inv.has(id) ? (u.inv = u.inv.filter((x) => x !== id)) : u.inv.push(id); } store(); refresh(); }, repaint() { for (const k in state) delete state[k]; }, hasStarts: (n) => [...devs.values()].some((d) => d.name === n && d.starts), get names() { return [...devs.values()].map((d) => d.name); },
  };
  function refresh() { for (const d of devs.values()) Object.assign(d, profile(d.name)); }
})();
