// Análisis (BPM, rejilla, tonalidad, onda) y síntesis de las pistas demo, fuera del hilo de la interfaz.
function analysisWorker() {
  const HOP = 256;

  function bands(L, R, sr) {
    const n = Math.floor(L.length / HOP), lo = new Float32Array(n), mi = new Float32Array(n), hi = new Float32Array(n);
    const env = new Float32Array(n);
    const a = 1 - Math.exp(-2 * Math.PI * 180 / sr), b = 1 - Math.exp(-2 * Math.PI * 2500 / sr);
    let l1 = 0, l2 = 0, m1 = 0, prevLow = 0, prevHi = 0;
    for (let c = 0; c < n; c++) {
      let pl = 0, pm = 0, ph = 0, el = 0, eh = 0;
      for (let k = c * HOP, e = k + HOP; k < e; k++) {
        const x = (L[k] + R[k]) / 2;
        l1 += a * (x - l1); l2 += a * (l1 - l2); m1 += b * (x - m1);
        const h = x - m1, m = m1 - l2;
        pl = Math.max(pl, Math.abs(l2)); pm = Math.max(pm, Math.abs(m)); ph = Math.max(ph, Math.abs(h));
        el += l2 * l2; eh += h * h;
      }
      lo[c] = pl; mi[c] = pm; hi[c] = ph;
      const gl = Math.log1p(300 * Math.sqrt(el / HOP)), gh = Math.log1p(300 * Math.sqrt(eh / HOP));
      env[c] = Math.max(0, gl - prevLow) + 0.35 * Math.max(0, gh - prevHi);
      prevLow = gl; prevHi = gh;
    }
    let top = 1e-6;
    for (let c = 0; c < n; c++) top = Math.max(top, lo[c], mi[c], hi[c]);
    const q = (f) => Uint8Array.from(f, (x) => Math.min(255, Math.sqrt(x / top) * 255));
    return { wave: { lo: q(lo), mi: q(mi), hi: q(hi) }, env };
  }

  // Pliega los ataques sobre un compás de prueba: cuanto más concentrados, mejor tempo.
  const BINS = 48;
  function fold(env, from, to, period) {
    const h = new Float32Array(BINS);
    for (let c = from; c < to; c++) if (env[c] > 0) {
      const x = ((c / period) % 1) * BINS, i = Math.floor(x), f = x - i;
      h[i % BINS] += env[c] * (1 - f); h[(i + 1) % BINS] += env[c] * f;
    }
    let s = 0, sum = 0, best = 0, bi = 0;
    for (let i = 0; i < BINS; i++) {
      const x = h[(i + BINS - 1) % BINS] * 0.5 + h[i] + h[(i + 1) % BINS] * 0.5;
      s += x * x; sum += x; if (x > best) { best = x; bi = i; }
    }
    return { s: s - sum * sum / BINS, bi, h }; // sin el fondo uniforme: solo cuenta lo concentrado
  }
  function tempo(env, sr) {
    const fps = sr / HOP, n = env.length;
    if (n < fps * 4) return { bpm: 120, first: 0 };
    const span = Math.min(n, Math.floor(fps * 60)), from = Math.floor((n - span) / 2);
    const prior = (b) => Math.exp(-0.5 * (Math.log2(b / 122) / 0.7) ** 2);
    let bpm = 120, bs = -1;
    for (let b = 70; b < 180; b += 0.1) {
      const s = fold(env, from, from + span, fps * 60 / b).s * prior(b);
      if (s > bs) { bs = s; bpm = b; }
    }
    const c0 = bpm; bs = -1;
    for (let b = c0 - 0.4; b <= c0 + 0.4; b += 0.01) {
      const s = fold(env, 0, n, fps * 60 / b).s;
      if (s > bs) { bs = s; bpm = b; }
    }
    const r = Math.round(bpm);
    if (Math.abs(r - bpm) < 0.12 && fold(env, 0, n, fps * 60 / r).s > bs * 0.9) bpm = r;
    bpm = Math.round(bpm * 100) / 100;
    const period = fps * 60 / bpm, f = fold(env, 0, n, period);
    let num = 0, den = 1e-9; // centroide alrededor del pico
    for (let d = -1; d <= 1; d++) { const w = f.h[(f.bi + d + BINS) % BINS]; num += w * d; den += w; }
    let phase = ((f.bi + num / den) / BINS * period + 0.5) * HOP;
    const beat = 60 / bpm * sr;
    phase = ((phase % beat) + beat) % beat;
    if (beat - phase < 0.012 * sr) phase = 0;
    return { bpm, first: phase };
  }

  function fft(re, im) {
    const n = re.length;
    for (let i = 1, j = 0; i < n; i++) {
      let b = n >> 1; for (; j & b; b >>= 1) j ^= b; j ^= b;
      if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; }
    }
    for (let len = 2; len <= n; len <<= 1) {
      const w = -2 * Math.PI / len;
      for (let k = 0; k < len / 2; k++) {
        const c = Math.cos(w * k), s = Math.sin(w * k);
        for (let i = k; i < n; i += len) {
          const o = i + len / 2, xr = re[o] * c - im[o] * s, xi = re[o] * s + im[o] * c;
          re[o] = re[i] - xr; im[o] = im[i] - xi; re[i] += xr; im[i] += xi;
        }
      }
    }
  }
  function key(L, R, sr) {
    const D = 8, N = 4096, need = N * D, chroma = new Float64Array(12), sr2 = sr / D;
    if (L.length < need) return '';
    const frames = Math.min(80, Math.floor(L.length / need));
    for (let f = 0; f < frames; f++) {
      const o = Math.floor(f * (L.length - need) / Math.max(1, frames - 1));
      const re = new Float64Array(N), im = new Float64Array(N);
      for (let i = 0; i < N; i++) {
        let s = 0; for (let k = 0; k < D; k++) s += L[o + i * D + k] + R[o + i * D + k];
        re[i] = s * (0.5 - 0.5 * Math.cos(2 * Math.PI * i / N));
      }
      fft(re, im);
      // Solo picos por encima de 130 Hz: así el bombo no arrastra la tonalidad.
      const fr = new Float64Array(12), mag = (k) => Math.hypot(re[k], im[k]); let sum = 1e-9;
      for (let k = Math.ceil(130 * N / sr2); k < 1400 * N / sr2; k++) {
        const m = mag(k), l = mag(k - 1), r = mag(k + 1); if (m < l || m < r) continue;
        const f = (k + 0.5 * (r - l) / (2 * m - l - r + 1e-12)) * sr2 / N, note = 69 + 12 * Math.log2(f / 440);
        if (Math.abs(note - Math.round(note)) > 0.3) continue;
        const pc = ((Math.round(note) % 12) + 12) % 12, w = Math.sqrt(m); fr[pc] += w; sum += w;
      }
      for (let i = 0; i < 12; i++) chroma[i] += fr[i] / sum;
    }
    const MAJ = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN = [6.33, 2.68, 3.52, 5.38, 2.6, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    const corr = (p, r) => {
      const ma = chroma.reduce((a, b) => a + b) / 12, mb = p.reduce((a, b) => a + b) / 12;
      let xy = 0, xx = 0, yy = 0;
      for (let i = 0; i < 12; i++) { const x = chroma[(i + r) % 12] - ma, y = p[i] - mb; xy += x * y; xx += x * x; yy += y * y; }
      return xy / Math.sqrt(xx * yy || 1);
    };
    let best = -2, out = '';
    const N_ = ['Do', 'Do♯', 'Re', 'Mi♭', 'Mi', 'Fa', 'Fa♯', 'Sol', 'La♭', 'La', 'Si♭', 'Si'];
    for (let r = 0; r < 12; r++) {
      const a = corr(MAJ, r), b = corr(MIN, r);
      if (a > best) { best = a; out = N_[r]; }
      if (b > best) { best = b; out = N_[r] + 'm'; }
    }
    return out;
  }

  // ---- Pistas demo: composiciones propias generadas por código ----
  const DEMOS = {
    d1: { bpm: 122, bars: 48, root: 45, prog: [[0, 3, 7, 10], [-4, 0, 3, 7], [-2, 2, 5, 9], [-5, -2, 2, 5]], bass: [0, 0, 1, 0, 0, 1, 0, 1], swing: 0.06, lead: [12, 15, 19, 15, 22, 19, 15, 10] },
    d2: { bpm: 128, bars: 48, root: 41, prog: [[0, 3, 7], [0, 3, 8], [0, 5, 8], [-2, 2, 5]], bass: [0, 1, 1, 1, 0, 1, 1, 1], swing: 0, lead: [24, 12, 15, 12, 19, 12, 17, 15] },
    d3: { bpm: 96, bars: 40, root: 43, prog: [[0, 4, 7], [-5, -1, 2], [-3, 0, 4], [5, 9, 12]], bass: [1, 0, 1, 1, 0, 1, 1, 0], swing: 0.03, lead: [16, 19, 24, 19, 16, 14, 12, 14], cumbia: true },
  };
  function demo(id, sr) {
    const d = DEMOS[id], spb = 60 / d.bpm, n = Math.ceil((d.bars * 4 * spb + 1) * sr);
    const L = new Float32Array(n), R = new Float32Array(n), hz = (m) => 440 * 2 ** ((m - 69) / 12);
    const voice = (t, dur, pan, fn) => {
      const o = Math.round(t * sr), len = Math.min(Math.round(dur * sr), n - o), gl = Math.min(1, 1 - pan), gr = Math.min(1, 1 + pan);
      for (let i = 0; i < len; i++) { const x = fn(i / sr); L[o + i] += x * gl; R[o + i] += x * gr; }
    };
    const kick = (t, g) => voice(t, 0.32, 0, (s) => g * Math.sin(2 * Math.PI * (48 * s + 5.2 * (1 - Math.exp(-s * 32)))) * Math.exp(-s * 9));
    const noise = (t, dur, dec, g, pan) => { let p = 0; voice(t, dur, pan, (s) => { const w = Math.random() * 2 - 1, y = w - p; p = w; return g * y * Math.exp(-s * dec); }); };
    const clap = (t) => { for (const o of [0, 0.011, 0.023]) noise(t + o, 0.16, 26, 0.13, 0.1); };
    const saw = (t, m, dur, g, cut, pan) => {
      const f = hz(m); let y = 0, z = 0;
      voice(t, dur, pan, (s) => {
        const x = 2 * ((f * s) % 1) - 1 + 0.6 * (2 * ((f * 1.006 * s) % 1) - 1);
        const a = 1 - Math.exp(-2 * Math.PI * (120 + cut * Math.exp(-s * 7)) / sr);
        y += a * (x - y); z += a * (y - z);
        return g * z * Math.min(1, s * 300) * Math.min(1, (dur - s) * 60);
      });
    };
    const bell = (t, m, g, pan) => { const f = hz(m); voice(t, 0.5, pan, (s) => g * Math.sin(2 * Math.PI * f * s + 1.5 * Math.exp(-s * 12) * Math.sin(4 * Math.PI * f * s)) * Math.exp(-s * 8)); };
    for (let bar = 0; bar < d.bars; bar++) {
      const p = bar / d.bars, ch = d.prog[bar % 4], t0 = bar * 4 * spb;
      const brk = p >= 0.5 && p < 0.6, drums = !brk, bass = p >= 0.16 && !brk && p < 0.9, chords = p >= 0.32 && p < 0.84, lead = (p >= 0.42 && p < 0.5) || (p >= 0.58 && p < 0.8);
      for (let s = 0; s < 16; s++) {
        const t = t0 + s * spb / 4 + (s % 2 ? d.swing * spb / 2 : 0);
        if (drums && s % 4 === 0) kick(t, 0.75);
        if (drums && s % 8 === 4 && p > 0.08) clap(t);
        if (d.cumbia) { if (s % 4 === 0 || s % 4 === 2 || s % 4 === 3) noise(t, 0.06, s % 4 ? 70 : 38, s % 4 ? 0.07 : 0.12, 0.35); }
        else if (drums && s % 4 === 2) noise(t, 0.12, 30, 0.11, -0.2);
        else if (p > 0.16) noise(t, 0.04, 90, 0.045, 0.3);
        if (bass && s % 2 === 0 && d.bass[s / 2]) saw(t, d.root - 12 + ch[0], spb * 0.42, 0.34, 700, 0);
        if (chords && (s === 3 || s === 6 || s === 11 || (brk && s === 14))) ch.forEach((c, i) => saw(t, d.root + 12 + c, spb * 0.55, 0.085, 2600 * (0.4 + p), i % 2 ? 0.4 : -0.4));
        if (lead && s % 2 === 0) bell(t, d.root + 12 + d.lead[(s / 2 + bar) % 8], 0.11, s % 4 ? 0.5 : -0.5);
      }
    }
    for (let i = 0; i < n; i++) { L[i] = Math.tanh(L[i] * 1.1); R[i] = Math.tanh(R[i] * 1.1); }
    return { L, R };
  }

  onmessage = ({ data: m }) => {
    try {
      let { L, R } = m, extra = {};
      if (m.demo) { ({ L, R } = demo(m.demo, m.sr)); extra = { L, R }; }
      if (m.analyze) {
        const { wave, env } = bands(L, R, m.sr);
        extra = { ...extra, wave, ...tempo(env, m.sr), key: key(L, R, m.sr), sr: m.sr, dur: L.length / m.sr };
      }
      postMessage({ id: m.id, ...extra }, extra.L ? [L.buffer, R.buffer] : []);
    } catch (e) { postMessage({ id: m.id, error: String(e) }); }
  };
}
