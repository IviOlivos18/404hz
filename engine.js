// Motor: contexto de audio, platos, canales, efectos, mezcla y grabación.
const Engine = (() => {
  const ctx = new (window.AudioContext || window.webkitAudioContext)({ latencyHint: 'interactive' });
  const sr = ctx.sampleRate;
  const blobURL = (fn, tail = '') => URL.createObjectURL(new Blob([`(${fn})()${tail}`], { type: 'text/javascript' }));

  // --- Workers de análisis con promesas: uno para los platos y otro para lo que puede esperar ---
  const analyst = () => {
    const worker = new Worker(blobURL(analysisWorker)), waiting = new Map(); let jobId = 0;
    worker.onmessage = ({ data }) => {
      const w = waiting.get(data.id); waiting.delete(data.id);
      data.error ? w.reject(new Error(data.error)) : w.resolve(data);
    };
    return (m, tr = []) => new Promise((resolve, reject) => {
      m.id = ++jobId; waiting.set(m.id, { resolve, reject }); worker.postMessage(m, tr);
    });
  };
  const job = analyst(); let later = null;
  const jobLater = (m) => (later ||= analyst())(m);

  const G = (v = 1) => { const g = ctx.createGain(); g.gain.value = v; return g; };
  const set = (p, v) => p.setTargetAtTime(v, ctx.currentTime, 0.012);
  const chain = (...n) => { n.reduce((a, b) => (a.connect(b), b)); return n[n.length - 1]; };

  // --- Salida: master → limitador → (split para auriculares) → altavoces ---
  const master = G(0.8), limiter = ctx.createDynamicsCompressor(), masterAn = ctx.createAnalyser();
  limiter.threshold.value = -3; limiter.knee.value = 2; limiter.ratio.value = 20; limiter.attack.value = 0.002; limiter.release.value = 0.12;
  masterAn.fftSize = 1024;
  chain(master, limiter, masterAn);
  const normal = G(1), split = G(0), cueBus = G(0.8);
  masterAn.connect(normal); normal.connect(ctx.destination);
  const monoM = G(1), monoC = G(1), merge = ctx.createChannelMerger(2);
  for (const m of [monoM, monoC]) { m.channelCount = 1; m.channelCountMode = 'explicit'; }
  masterAn.connect(monoM); cueBus.connect(monoC);
  monoM.connect(merge, 0, 0); monoC.connect(merge, 0, 1);
  chain(merge, split, ctx.destination);
  // Cascos por los canales 3-4 de la interfaz (la mayoría de controladores con salida propia).
  const quad = ctx.createChannelMerger(4), sM = ctx.createChannelSplitter(2), sC = ctx.createChannelSplitter(2);
  const stereoCue = G(1); stereoCue.channelCount = 2; stereoCue.channelCountMode = 'explicit'; cueBus.connect(stereoCue);
  masterAn.connect(sM); stereoCue.connect(sC); sM.connect(quad, 0, 0); sM.connect(quad, 1, 1); sC.connect(quad, 0, 2); sC.connect(quad, 1, 3);
  // Cascos en otro aparato: flujo aparte hacia un <audio> con su propia salida.
  const cueStream = ctx.createMediaStreamDestination(), cueEl = new Audio(); cueEl.srcObject = cueStream.stream;
  // Mezcla de cascos: 0 = solo preescucha, 1 = solo master.
  const pflBus = G(1), mixBus = G(0), liveCue = G(1);
  pflBus.connect(liveCue); chain(masterAn, mixBus, liveCue, cueBus);
  const previewMaster = G(), previewPfl = G(), previewLimit = ctx.createDynamicsCompressor();
  for (const k of ['threshold', 'knee', 'ratio', 'attack', 'release']) previewLimit[k].value = limiter[k].value;
  previewMaster.connect(previewLimit);
  const previewLevel = G(0), previewPflLevel = G(0);
  chain(previewLimit, previewLevel, cueBus); chain(previewPfl, previewPflLevel, cueBus);
  let rehearsing = false, cueBalance = 0;
  function routePreview() {
    const solo = rehearsing && Object.values(rehearsal).some((d) => d.monitor);
    set(previewLevel.gain, rehearsing ? (solo ? Math.sin(cueBalance * Math.PI / 2) : 1) : 0);
    set(previewPflLevel.gain, solo ? Math.cos(cueBalance * Math.PI / 2) : 0);
  }
  const cueMix = (v) => { cueBalance = v; set(pflBus.gain, Math.cos(v * Math.PI / 2)); set(mixBus.gain, Math.sin(v * Math.PI / 2)); routePreview(); };
  // out: id de la salida principal ('' = sistema). mode: off | quad | split | device.
  async function setOutputs({ out = '', mode = 'off', cue = '' }) {
    const dst = ctx.destination;
    for (const n of [quad, cueBus]) { try { n.disconnect(n === quad ? dst : cueStream); } catch { /* no estaba conectado */ } }
    cueEl.pause(); set(normal.gain, 1); set(split.gain, 0); dst.channelCount = Math.min(2, dst.maxChannelCount); dst.channelInterpretation = 'speakers';
    if (ctx.setSinkId) { if ((ctx.sinkId || '') !== out) await ctx.setSinkId(out); } else if (out) throw new Error('este navegador no permite elegir la salida');
    const channels = dst.maxChannelCount;
    if (mode === 'quad') {
      if (channels < 4) return { ok: false, channels };
      dst.channelCount = 4; dst.channelInterpretation = 'discrete'; set(normal.gain, 0); quad.connect(dst);
    } else if (mode === 'split') { set(normal.gain, 0); set(split.gain, 1); }
    else if (mode === 'device') { await cueEl.setSinkId(cue); cueBus.connect(cueStream); await cueEl.play(); }
    return { ok: true, channels };
  }
  function testTone(where) {
    const t = ctx.currentTime, g = G(0); g.connect(where === 'cue' ? cueBus : limiter);
    [0, 0.28].forEach((d, i) => { const o = ctx.createOscillator(); o.frequency.value = where === 'cue' ? 660 + 220 * i : 330 + 110 * i; o.connect(g); o.start(t + d); o.stop(t + d + 0.22); g.gain.setTargetAtTime(0.3, t + d, 0.01); g.gain.setTargetAtTime(0, t + d + 0.16, 0.015); });
    setTimeout(() => g.disconnect(), 900);
  }

  function impulse(sec) {
    const b = ctx.createBuffer(2, sr * sec, sr);
    for (let c = 0; c < 2; c++) {
      const d = b.getChannelData(c); let y = 0;
      for (let i = 0; i < d.length; i++) { y += 0.45 * (Math.random() * 2 - 1 - y); d[i] = y * (1 - i / d.length) ** 3; }
    }
    return b;
  }

  // --- Efectos: seco siempre presente; echo/reverb/flanger suman, gate corta ---
  function makeFx() {
    const input = G(), gate = G(), out = G();
    chain(input, gate, out);
    const echoIn = G(0), echo = ctx.createDelay(4), fb = G(0.5), tone = ctx.createBiquadFilter();
    tone.type = 'highpass'; tone.frequency.value = 250;
    chain(input, echoIn, echo, tone, out); chain(tone, fb, echo);
    const revIn = G(0), conv = ctx.createConvolver(); conv.buffer = impulse(2.6);
    chain(input, revIn, conv, out);
    const flIn = G(0), fl = ctx.createDelay(0.05), flFb = G(0.6), lfo = ctx.createOscillator(), depth = G(0.0022);
    fl.delayTime.value = 0.003; lfo.frequency.value = 0.25;
    chain(input, flIn, fl, out); chain(fl, flFb, fl); chain(lfo, depth, fl.delayTime); lfo.start();
    // Distorsión y robot: sustituyen parte de la señal seca.
    const curve = new Float32Array(1025).map((_, i) => Math.tanh((i / 512 - 1) * 14) * 0.5);
    const diIn = G(0), shaper = ctx.createWaveShaper(); shaper.curve = curve; shaper.oversample = '2x'; chain(input, diIn, shaper, out);
    const roIn = G(0), ring = G(0), car = ctx.createOscillator(); car.frequency.value = 90; car.connect(ring.gain); car.start(); chain(input, roIn, ring, out);
    // Phaser: cadena de pasa-todo modulados que se suma a la señal seca.
    const phIn = G(0), stages = [400, 700, 1100, 1700].map((f) => { const b = ctx.createBiquadFilter(); b.type = 'allpass'; b.frequency.value = f; b.Q.value = 0.7; return b; });
    const phL = ctx.createOscillator(), phD = G(1800); phL.frequency.value = 0.35; phL.connect(phD); stages.forEach((b) => phD.connect(b.detune)); phL.start(); chain(input, phIn, ...stages, out);
    let dry = 1, gateTarget = 1;
    const st = { type: 'echo', on: false, amt: 0.5, beats: 0.5, beatSec: 0.5 };
    const apply = () => {
      const a = st.on ? st.amt : 0, is = (t) => (st.type === t ? a : 0);
      set(echoIn.gain, is('echo')); set(fb.gain, 0.3 + 0.45 * st.amt);
      echo.delayTime.setTargetAtTime(Math.min(3.9, st.beats * st.beatSec), ctx.currentTime, 0.05);
      set(revIn.gain, is('reverb') * 1.3); set(flIn.gain, is('flanger'));
      set(diIn.gain, is('dist')); set(roIn.gain, is('robot') * 1.6); set(phIn.gain, is('phaser')); dry = 1 - 0.9 * Math.max(is('dist'), is('robot'));
    };
    // El gate sigue la fase del plato, incluso cuando la interfaz no se dibuja.
    const gateAt = (phase) => {
      const cut = st.on && st.type === 'gate' && ((phase / st.beats) % 1 + 1) % 1 > 0.5;
      const gain = cut ? 1 - st.amt : dry;
      if (gain !== gateTarget) { gateTarget = gain; gate.gain.setTargetAtTime(gain, ctx.currentTime, 0.004); }
    };
    return { input, out, st, apply, gateAt };
  }

  class Deck {
    constructor(name, output = master, monitor = pflBus) {
      Object.assign(this, {
        name, track: null, loaded: false, playing: false, p: 0, at: 0, v: 0, seq: 0, n: 0,
        pitch: 0, range: 0.08, sync: false, keylock: true, scratching: false, bend: 0, hold: 0, lastLoop: null,
        loop: null, sent: 1, vol: 1, x: 1, token: 0, onend: null,
      });
      this.gain = G(); this.low = ctx.createBiquadFilter(); this.mid = ctx.createBiquadFilter(); this.high = ctx.createBiquadFilter();
      this.low.type = 'lowshelf'; this.low.frequency.value = 220;
      this.mid.type = 'peaking'; this.mid.frequency.value = 1000; this.mid.Q.value = 0.6;
      this.high.type = 'highshelf'; this.high.frequency.value = 3800;
      this.lp = ctx.createBiquadFilter(); this.hp = ctx.createBiquadFilter();
      this.lp.type = 'lowpass'; this.lp.frequency.value = 20000; this.hp.type = 'highpass'; this.hp.frequency.value = 10;
      this.lp.Q.value = this.hp.Q.value = 2;
      this.fx = makeFx(); this.an = ctx.createAnalyser(); this.an.fftSize = 1024;
      this.fader = G(); this.xf = G(); this.pfl = G(0);
      chain(this.gain, this.low, this.mid, this.high, this.lp, this.hp, this.fx.input);
      chain(this.fx.out, this.an, this.fader, this.xf, output); chain(this.an, this.pfl, monitor);
      this.isRehearsal = output === previewMaster;
    }
    init() {
      this.node = new AudioWorkletNode(ctx, 'hz404-deck', { numberOfInputs: 0, outputChannelCount: [2] });
      this.node.connect(this.gain);
      this.node.port.onmessage = ({ data: m }) => {
        if (m.t === 'snapshot') { this.onSnapshot?.(m); return; }
        if (m.seq !== this.seq) return;
        if (m.t === 'end') { this.playing = false; this.p = this.n; this.v = 0; this.onend?.(); }
        else { this.p = m.p; this.v = m.v; this.at = m.at; }
      };
    }
    send(m, tr) { this.node.port.postMessage(m, tr || []); }
    snapshot() {
      if (!this.loaded) return Promise.resolve(null);
      const id = this.snapshotId = (this.snapshotId || 0) + 1;
      return new Promise((resolve, reject) => {
        const timeout = setTimeout(() => { this.onSnapshot = null; reject(new Error('El motor de audio no respondió')); }, 5000);
        this.onSnapshot = (state) => {
          if (state.id !== id) return;
          clearTimeout(timeout); this.onSnapshot = null; resolve(state);
        };
        this.send({ t: 'snapshot', id });
      });
    }
    clear() {
      this.playing = this.loaded = this.monitor = this.touched = this.preview = false;
      this.track = this.overview = this.loop = this.lastLoop = null;
      this.hold = this.bend = this.v = this.p = this.n = 0;
      this.fx.st.on = false; this.fx.apply(); this.cueOn(false);
      this.send({ t: 'unload', seq: ++this.seq });
    }
    load(track, L, R) {
      this.n = L.length; this.track = track; this.loaded = true; this.playing = false; this.p = 0; this.v = 0;
      this.loop = this.lastLoop = null; this.hold = 0; this.sent = 1; this.scratching = false; this.cue = track.first || 0;
      this.send({ t: 'load', L, R, seq: ++this.seq }, [L.buffer, R.buffer]);
      this.send({ t: 'rate', v: 1 }); this.seek(this.cue);
    }
    get pos() {
      const dt = Math.min(0.1, Math.max(-0.1, ctx.currentTime - this.at));
      return Math.max(0, Math.min(this.n, this.p + dt * this.v * sr));
    }
    get beat() { return 60 / (this.track?.bpm || 120) * sr; }
    get rate() { return this.synced ?? 1 + this.pitch; }
    get bpm() { return (this.track?.bpm || 0) * this.rate; }
    beatPos(p = this.pos) { return (p - (this.track?.first || 0)) / this.beat; }
    seek(p) {
      p = Math.max(0, Math.min(this.n - 1, p)); this.p = p; this.at = ctx.currentTime;
      this.send({ t: 'seek', p, seq: ++this.seq });
      if (this.loop && (p < this.loop.s || p >= this.loop.e)) this.setLoop(null);
    }
    shift(d) { this.p = Math.max(0, this.pos + d); this.at = ctx.currentTime; this.send({ t: 'shift', d, seq: ++this.seq }); }
    play(on = !this.playing) {
      if (!this.loaded) return;
      if (on && this.pos >= this.n - 1) this.seek(this.cue);
      this.playing = on; this.send({ t: 'play', on });
      if (!on) this.p = this.pos, this.v = 0;
    }
    // Salto cuantizado: conserva la fase del compás mientras suena.
    jump(to, quant) {
      if (quant && this.playing) { let f = (this.pos - to) / this.beat; f -= Math.floor(f); if (f > 0.5) f -= 1; to += f * this.beat; }
      this.seek(to);
    }
    setLoop(beats, quant = true) {
      if (!beats) { this.loop = null; this.send({ t: 'loop' }); return; }
      let s = this.loop ? this.loop.s : this.pos;
      if (!this.loop && quant) {
        const g = Math.min(1, beats); s = Math.max(0, this.track.first + Math.floor(this.beatPos(s) / g + 1e-3) * g * this.beat);
      }
      this.loop = this.lastLoop = { s, e: s + beats * this.beat, beats };
      this.send({ t: 'loop', s, e: this.loop.e });
    }
    reloop() { // sale del loop o vuelve al último
      if (this.loop) return this.setLoop(null); const l = this.lastLoop; if (!l) return;
      this.loop = l; this.send({ t: 'loop', s: l.s, e: l.e }); if (this.pos < l.s || this.pos >= l.e) this.jump(l.s, false);
    }
    // Sync de un toque: el punto actual pasa a ser pulso, iguala el tempo y encaja la fase.
    tapSync(o) {
      this.track.first = this.pos % this.beat; if (!o.loaded) return; this.sync = true; this.follow(o); if (this.synced == null) { this.sync = false; return; }
      let k = 1, r = o.bpm / this.track.bpm; while (r > 1.42) { r /= 2; k *= 2; } while (r < 0.71) { r *= 2; k /= 2; }
      this.pitch = this.synced - 1; this.sync = false; this.synced = null;
      if (this.playing && o.playing) { let e = o.beatPos() / k - this.beatPos(); e -= Math.round(e); this.shift(e * this.beat); }
    }
    scratch(on) { if (this.loaded) { this.scratching = on; this.send({ t: 'scratch', on }); } }
    move(d) { this.send({ t: 'move', d }); }
    setKeylock(on) { this.keylock = on; this.send({ t: 'keylock', on }); }
    // Iguala tempo y corrige la fase con ajustes mínimos de velocidad.
    follow(o) {
      let r = null;
      if (this.sync && this.loaded && o.loaded && this.track.bpm && o.track.bpm) {
        let k = 1; r = o.bpm / this.track.bpm;
        while (r > 1.42) { r /= 2; k *= 2; } while (r < 0.71) { r *= 2; k /= 2; }
        this.synced = r;
        if (this.playing && o.playing && !this.scratching && !o.scratching && !this.hold && Math.abs(this.v - this.sent) < 0.01) {
          let e = o.beatPos() / k - this.beatPos(); e -= Math.round(e);
          if (Math.abs(e) > 0.06) this.shift(e * this.beat);
          else if (Math.abs(e) > 0.006) r *= 1 + Math.max(-0.02, Math.min(0.02, e * 0.5));
        }
      } else this.synced = null;
      const v = (r ?? this.rate) * (1 + this.bend + this.hold);
      this.bend = Math.abs(this.bend) < 0.002 ? 0 : this.bend * 0.88;
      if (this.loaded && Math.abs(v - this.sent) > 1e-6) { this.sent = v; this.send({ t: 'rate', v }); }
      const bs = 60 / (this.bpm || 120);
      if (Math.abs(bs - this.fx.st.beatSec) > 1e-3) { this.fx.st.beatSec = bs; this.fx.apply(); }
      if (this.loaded) this.fx.gateAt(this.beatPos());
    }
    eq(band, v) { set(this[band].gain, v < 0.5 ? -40 * (1 - 2 * v) ** 1.6 : 9 * (2 * v - 1)); }
    filter(v) {
      const d = Math.abs(v - 0.5) < 0.02 ? 0 : v - 0.5;
      set(this.lp.frequency, d < 0 ? 20000 * (90 / 20000) ** (-2 * d) : 20000);
      set(this.hp.frequency, d > 0 ? 20 * (7000 / 20) ** (2 * d) : 10);
    }
    trim(v) { set(this.gain.gain, (v * 2) ** 1.7); }
    volume(v) { this.vol = v; set(this.fader.gain, v ** 1.6); }
    cueOn(on) { this.monitor = on; set(this.pfl.gain, on ? 1 : 0); if (this.isRehearsal) routePreview(); }
  }

  const decks = { A: new Deck('A'), B: new Deck('B') };
  const rehearsal = {};
  function initRehearsal() {
    for (const name of Object.keys(decks)) {
      if (rehearsal[name]) continue;
      const deck = new Deck(name, previewMaster, previewPfl);
      deck.init(); rehearsal[name] = deck;
    }
  }
  const crossfade = (x) => {
    const pair = rehearsing ? rehearsal : decks;
    set(pair.A.xf.gain, Math.cos(Math.max(0, x - 0.5) * Math.PI));
    set(pair.B.xf.gain, Math.cos(Math.max(0, 0.5 - x) * Math.PI));
  };
  function monitorRehearsal(on) {
    rehearsing = on; set(liveCue.gain, on ? 0 : 1); routePreview();
  }

  const buf = new Float32Array(1024);
  const level = (an) => { an.getFloatTimeDomainData(buf); let m = 0; for (const x of buf) m = Math.max(m, Math.abs(x)); return m; };

  // --- Sampler sintetizado ---
  const rnd = () => Math.random() * 2 - 1, TAU = 2 * Math.PI;
  const sweep = (f0, f1, d) => (s) => TAU * (f0 * s + (f1 - f0) * s * s / (2 * d));
  const PADS = [
    ['Bombo', 0.5, (s) => Math.sin(TAU * (46 * s + 6 * (1 - Math.exp(-s * 30)))) * Math.exp(-s * 6)],
    ['Caja', 0.3, (s) => (0.6 * rnd() + 0.5 * Math.sin(TAU * 190 * s)) * Math.exp(-s * 17)],
    ['Palmas', 0.35, (s) => 0.8 * rnd() * (s < 0.03 ? 1 - ((s * 100) % 1) : Math.exp(-(s - 0.03) * 18))],
    ['Platillo', 1.4, (s) => 0.45 * (rnd() - 0.3 * rnd()) * Math.exp(-s * 3.2)],
    ['Bocina', 1.1, (s) => 0.22 * [1, 1.012, 1.5, 2.01].reduce((a, k) => a + Math.sign(Math.sin(TAU * 311 * k * (s - 0.02 * Math.exp(-s * 25)))), 0) * Math.min(1, (1.1 - s) * 6)],
    ['Sirena', 2, (s) => 0.4 * Math.sin(TAU * 800 * s - 90 * Math.cos(TAU * 1.5 * s)) * Math.min(1, (2 - s) * 4)],
    ['Láser', 0.45, (s) => 0.5 * Math.sin(TAU * 260 * (1 - Math.exp(-s * 13)) + TAU * 90 * s) * Math.exp(-s * 6)],
    ['Subida', 4, (s) => (0.3 * rnd() + 0.25 * Math.sin(sweep(180, 1900, 4)(s))) * (s / 4) ** 1.7],
  ];
  const sampler = G(0.7), previewSampler = G(0.7); sampler.connect(master); previewSampler.connect(previewMaster);
  const synth = (pads) => pads.map(([, d, f]) => {
    const b = ctx.createBuffer(1, Math.ceil(d * sr), sr), c = b.getChannelData(0);
    for (let i = 0; i < c.length; i++) c[i] = f(i / sr) * Math.min(1, (c.length - i) / 200);
    return b;
  });
  // Cada pad guarda su última voz; en ensayo usa otra casilla, para no cortar lo que suena en vivo.
  let padSet = synth(PADS).map((buffer) => ({ buffer }));
  const auditionPads = new Set(), voices = [], slot = (i) => (rehearsing ? i + 8 : i);
  const stopVoice = (k) => { const v = voices[k]; if (!v) return; voices[k] = null; v.g.gain.setTargetAtTime(0, ctx.currentTime, 0.01); v.s.stop(ctx.currentTime + 0.08); };
  const pad = (i, rate = 1, wait = 0) => {
    const p = padSet[i], k = slot(i); if (!p) return;
    if (p.mode === 'loop' && voices[k]) return stopVoice(k);
    if (p.mode) stopVoice(k);
    const s = ctx.createBufferSource(), g = G(p.vol ?? 1), v = { s, g }; s.buffer = p.buffer; s.loop = p.mode === 'loop'; s.playbackRate.value = rate; s.connect(g); g.connect(rehearsing ? previewSampler : sampler);
    if (rehearsing) auditionPads.add(s);
    s.onended = () => { auditionPads.delete(s); g.disconnect(); if (voices[k] === v) voices[k] = null; };
    voices[k] = v; s.start(ctx.currentTime + wait);
  };
  const padUp = (i) => { if (padSet[i]?.mode === 'hold') stopVoice(slot(i)); };
  const stopPads = () => { for (let i = 0; i < 8; i++) stopVoice(slot(i)); };
  const useSamples = (l) => { for (let i = 0; i < 16; i++) stopVoice(i); padSet = l; };
  function clearRehearsal() {
    for (const s of auditionPads) s.stop();
    auditionPads.clear(); Object.values(rehearsal).forEach((d) => d.clear());
  }

  // --- Grabación del master ---
  let rec = null;
  const record = (video) => {
    if (rec) { rec.stop(); rec = null; return false; }
    const dest = ctx.createMediaStreamDestination(); masterAn.connect(dest);
    if (video) video.getVideoTracks().forEach((t) => dest.stream.addTrack(t));
    const mime = (video ? ['video/webm;codecs=vp8,opus', 'video/mp4', 'video/webm'] : ['audio/webm;codecs=opus', 'audio/mp4', 'audio/ogg']).find((m) => MediaRecorder.isTypeSupported(m));
    const r = new MediaRecorder(dest.stream, { mimeType: mime, audioBitsPerSecond: 256000, videoBitsPerSecond: 6e6 }), parts = [];
    r.ondataavailable = (e) => parts.push(e.data);
    r.onstop = () => {
      masterAn.disconnect(dest); video?.getVideoTracks().forEach((t) => t.stop());
      const a = document.createElement('a'), ext = mime.includes('mp4') ? (video ? 'mp4' : 'm4a') : mime.includes('ogg') ? 'ogg' : 'webm';
      a.href = URL.createObjectURL(new Blob(parts, { type: mime }));
      const dj = (localStorage.getItem('hz404.dj') || '').replace(/[^\p{L}\p{N} _-]/gu, '').trim();
      a.download = `${dj ? `${dj} - ` : ''}sesion-${new Date().toISOString().slice(0, 16).replace(/[T:]/g, '-')}.${ext}`; a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 60000);
    };
    r.start(1000); rec = r; return true;
  };

  const ready = ctx.audioWorklet.addModule(
    // Con file:// (doble clic o Electron) Chromium no admite blobs para worklets; data: sí.
    `data:text/javascript;charset=utf-8,${encodeURIComponent(`(${deckWorklet})()`)}`).then(() => { decks.A.init(); decks.B.init(); });
  return {
    ctx, sr, HOP: 256, decks, rehearsal, ready, job, jobLater, crossfade, level, masterAn, setOutputs, testTone, cueMix, record, pad, PADS,
    monitorRehearsal, clearRehearsal, initRehearsal,
    routePrelisten: (el) => ctx.createMediaElementSource(el).connect(cueBus),
    usePads: (p) => useSamples(synth(p).map((buffer) => ({ buffer }))), useSamples, padUp, stopPads, padOn: (i) => !!voices[slot(i)],
    masterVol: (v) => set((rehearsing ? previewMaster : master).gain, v ** 1.6 * 1.3), samplerVol: (v) => set((rehearsing ? previewSampler : sampler).gain, v ** 1.6 * 1.5), cueVol: (v) => set(cueBus.gain, v * 1.4),
  };
})();
