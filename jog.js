// Discos: cuatro estilos propios. El giro es real (33⅓ rpm: 1,8 s por vuelta) y la marca blanca sirve de guía al hacer scratch.
const JOGS = { flat: 'Plano', vinyl: 'Vinilo', wave: 'Onda circular', dial: 'Aguja' };
let jogStyle = JOGS[localStorage.getItem('hz404.jog')] ? localStorage.getItem('hz404.jog') : 'flat';
const jogArt = {}, jogPaint = new WeakMap(), jogFonts = new WeakMap();
function jogBase(d, S) {
  const key = [S, jogStyle, COL[d.name], WELL.c, WELL.p].join(), wave = jogStyle === 'wave' ? d.track?.wave : null;
  const had = jogArt[d.name]; if (had?.key === key && had.wave === wave) return had.c;
  const c = document.createElement('canvas'), g = c.getContext('2d'), r = S / 2, T = 2 * Math.PI, col = COL[d.name]; c.width = c.height = S; g.translate(r, r);
  const disc = (rad, fill) => { g.beginPath(); g.arc(0, 0, rad, 0, T); g.fillStyle = fill; g.fill(); };
  if (jogStyle === 'flat') { disc(r * 0.98, blend(WELL.p, '#ffffff', 0.05)); disc(r * 0.86, blend(WELL.c, WELL.p, 0.35)); g.lineWidth = r * 0.01; g.strokeStyle = blend(WELL.p, '#ffffff', 0.16); g.beginPath(); g.arc(0, 0, r * 0.86, 0, T); g.stroke(); }
  else if (jogStyle === 'vinyl') {
    disc(r * 0.98, blend(WELL.c, '#000000', 0.35)); g.lineWidth = Math.max(0.6, S / 420);
    for (let k = 0.41; k < 0.93; k += 0.021) { const gap = Math.abs(k - 0.578) < 0.011 || Math.abs(k - 0.767) < 0.011; g.beginPath(); g.arc(0, 0, r * k, 0, T); g.strokeStyle = gap ? '#00000090' : `rgba(255,255,255,${0.045 + 0.035 * Math.sin(k * 90)})`; g.stroke(); }
    const shine = g.createConicGradient(0.5, 0, 0); for (const [at, a] of [[0, 0], [0.07, 0.17], [0.14, 0], [0.5, 0], [0.57, 0.13], [0.64, 0], [1, 0]]) shine.addColorStop(at, `rgba(255,255,255,${a})`); g.beginPath(); g.arc(0, 0, r * 0.93, 0, T); g.arc(0, 0, r * 0.39, 0, T, true); g.fillStyle = shine; g.fill();
  } else if (jogStyle === 'wave') {
    disc(r * 0.98, WELL.c); const w = d.loaded && d.track.wave, N = 150; g.lineCap = 'round'; g.lineWidth = r * 0.022;
    for (let i = 0; i < N; i++) { let v = 0.04; if (w) { const n = w.lo.length, a = Math.floor(i * n / N), b = Math.max(a + 1, Math.floor((i + 1) * n / N)); let s = 0; for (let j = a; j < b; j++) s += Math.max(w.lo[j] || 0, w.mi[j] || 0); v = Math.max(0.04, Math.min(1, s / (b - a) / 200)); } const a = -T / 4 + i / N * T; g.strokeStyle = blend(col, WELL.c, 0.15); g.beginPath(); g.moveTo(Math.cos(a) * r * 0.64, Math.sin(a) * r * 0.64); g.lineTo(Math.cos(a) * r * (0.64 + 0.3 * v), Math.sin(a) * r * (0.64 + 0.3 * v)); g.stroke(); }
  } else { disc(r * 0.98, WELL.c); disc(r * 0.86, blend(WELL.p, '#ffffff', 0.05)); g.strokeStyle = blend(WELL.p, '#ffffff', 0.3); for (let i = 0; i < 60; i++) { const a = i / 60 * T, big = i % 5 === 0; g.lineWidth = r * (big ? 0.018 : 0.009); g.beginPath(); g.moveTo(Math.cos(a) * r * 0.82, Math.sin(a) * r * 0.82); g.lineTo(Math.cos(a) * r * (big ? 0.73 : 0.77), Math.sin(a) * r * (big ? 0.73 : 0.77)); g.stroke(); } }
  jogArt[d.name] = { key, wave, c }; return c;
}
function drawJog(d) {
  const c = $('.jog', d.el), resized = fit(c), S = c.width;
  if (!S || !c.height) return;
  const pos = d.loaded ? Math.round(d.pos) : 0, beat = d.loaded ? ((Math.floor(d.beatPos(pos) + 1e-3) % 4) + 4) % 4 : -1;
  const base = jogBase(d, S), key = [pos, d.n, beat, d.loaded, d.scratching].join('|'), previous = jogPaint.get(c);
  if (!resized && previous?.base === base && previous.key === key) return;
  jogPaint.set(c, { base, key });
  const g = c.getContext('2d'), r = S / 2, T = 2 * Math.PI, col = COL[d.name], ink = '#f4efe9';
  const turn = pos / sr / 1.8 * T, part = d.loaded ? clamp(pos / d.n, 0, 1) : 0;
  const arc = (rad, a0, a1, w, x) => { g.beginPath(); g.arc(0, 0, rad, a0, a1); g.lineWidth = w; g.strokeStyle = x; g.stroke(); }, disc = (x, y, rad, f) => { g.beginPath(); g.arc(x, y, rad, 0, T); g.fillStyle = f; g.fill(); }, text = (t, y, px, f, w = 700) => {
    if (!jogFonts.has(c)) jogFonts.set(c, getComputedStyle(c).fontFamily);
    g.font = `${w} ${px}px ${jogFonts.get(c)}`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = f; g.fillText(t, 0, y);
  };
  g.clearRect(0, 0, S, S); g.drawImage(base, 0, 0); g.save(); g.translate(r, r);
  if (jogStyle === 'flat') { // arco = avance, aguja = giro, centro = pulso del compás
    if (part) arc(r * 0.92, -T / 4, -T / 4 + T * part, r * 0.05, col);
    for (let i = 0; i < 4; i++) arc(r * 0.2, -T / 4 + i * T / 4 + 0.16, i * T / 4 - 0.16, r * 0.075, i === beat ? ink : d.loaded ? col : blend(WELL.p, '#ffffff', 0.25)); disc(0, 0, r * 0.075, d.loaded ? col : blend(WELL.p, '#ffffff', 0.25));
    g.rotate(turn); g.lineCap = 'round'; g.beginPath(); g.moveTo(0, -r * 0.36); g.lineTo(0, -r * 0.76); g.lineWidth = r * 0.07; g.strokeStyle = d.scratching ? ink : d.loaded ? col : blend(WELL.p, '#ffffff', 0.25); g.stroke();
  } else if (jogStyle === 'vinyl') {
    arc(r * 0.955, 0, T, r * 0.035, blend(WELL.p, '#ffffff', 0.12)); if (part) arc(r * 0.955, -T / 4, -T / 4 + T * part, r * 0.035, col);
    g.save(); g.rotate(turn); g.fillStyle = ink; g.fillRect(-r * 0.012, -r * 0.9, r * 0.024, r * 0.46); disc(0, 0, r * 0.37, d.loaded ? col : blend(col, WELL.c, 0.6)); arc(r * 0.31, 0, T, r * 0.01, '#00000055'); // etiqueta
    for (let i = 0; i < 4; i++) { const a = -T / 4 + i * T / 4; disc(Math.cos(a) * r * 0.225, Math.sin(a) * r * 0.225, r * 0.034, i === beat ? ink : '#00000045'); } text(d.name, r * 0.01, r * 0.2, '#171619'); g.restore(); if (d.scratching) arc(r * 0.39, 0, T, r * 0.025, ink);
  } else if (jogStyle === 'wave') {
    if (d.loaded) { g.beginPath(); g.moveTo(0, 0); g.arc(0, 0, r * 0.97, -T / 4, -T / 4 + T * part); g.closePath(); g.fillStyle = `${WELL.c}b0`; g.fill(); const a = -T / 4 + T * part; g.beginPath(); g.moveTo(Math.cos(a) * r * 0.6, Math.sin(a) * r * 0.6); g.lineTo(Math.cos(a) * r * 0.97, Math.sin(a) * r * 0.97); g.lineWidth = r * 0.02; g.strokeStyle = ink; g.stroke(); }
    disc(0, 0, r * 0.56, blend(WELL.p, '#ffffff', d.scratching ? 0.2 : 0.08)); for (let i = 0; i < 4; i++) arc(r * 0.5, -T / 4 + i * T / 4 + 0.08, (i + 1) * T / 4 - T / 4 - 0.08, r * 0.035, i === beat ? col : blend(WELL.p, '#ffffff', 0.2));
    disc(Math.sin(turn) * r * 0.38, -Math.cos(turn) * r * 0.38, r * 0.05, ink); text(d.loaded ? fmt((d.n - d.pos) / sr) : d.name, 0, r * 0.2, ink);
  } else {
    arc(r * 0.92, 0, T, r * 0.05, blend(WELL.p, '#ffffff', 0.1)); if (part) arc(r * 0.92, -T / 4, -T / 4 + T * part, r * 0.05, col);
    text(d.loaded ? fmt((d.n - d.pos) / sr) : '–:––', r * 0.42, r * 0.17, ink); for (let i = 0; i < 4; i++) disc((i - 1.5) * r * 0.13, r * 0.62, r * 0.035, i === beat ? col : blend(WELL.p, '#ffffff', 0.25));
    g.rotate(turn); g.beginPath(); g.moveTo(-r * 0.035, r * 0.12); g.lineTo(-r * 0.012, -r * 0.72); g.lineTo(r * 0.012, -r * 0.72); g.lineTo(r * 0.035, r * 0.12); g.closePath(); g.fillStyle = col; g.fill(); disc(0, 0, r * 0.075, d.scratching ? ink : col); disc(0, 0, r * 0.03, WELL.c);
  }
  g.restore();
}
