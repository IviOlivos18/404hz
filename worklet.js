// Reproductor de cada plato: corre en el hilo de audio.
// Velocidad variable, scratch, loops exactos a la muestra y key lock (WSOLA).
function deckWorklet() {
  const H = 1024; // salto de grano del key lock
  const crossfadeWindow = new Float64Array(H);
  for (let i = 0; i < H; i++) crossfadeWindow[i] = 0.5 - 0.5 * Math.cos(Math.PI * i / H);
  const SEARCH = 480, FINE = 5, STRIDE = 8, REFERENCE = 64;
  const MARGIN = SEARCH + FINE;
  class DeckProcessor extends AudioWorkletProcessor {
    constructor() {
      super();
      Object.assign(this, {
        L: null, R: null, n: 0, pos: 0, v: 0, rate: 1, playing: false,
        scr: false, target: 0, loop: null, keylock: true, seq: 0,
        i: 0, gP: 0, gC: 0, grains: false, silent: true,
        jump: false, idle: false, oL: 0, oR: 0, lL: 0, lR: 0,
      });
      this.reference = new Float64Array(REFERENCE);
      this.candidates = new Float64Array(2 * MARGIN + (REFERENCE - 1) * STRIDE + 1);
      this.port.onmessage = (e) => this.msg(e.data);
    }
    msg(m) {
      switch (m.t) {
        case 'snapshot':
          this.port.postMessage({ t: 'snapshot', id: m.id, L: this.L, R: this.R, seq: this.seq });
          break;
        case 'unload':
          this.L = this.R = null; this.playing = false; this.scr = false; this.seq = m.seq;
          break;
        case 'load':
          this.L = m.L; this.R = m.R; this.n = m.L.length;
          this.pos = 0; this.v = 0; this.playing = false; this.scr = false;
          this.loop = null; this.grains = false; this.jump = true; this.seq = m.seq;
          break;
        case 'play': this.playing = m.on; break;
        case 'rate': this.rate = m.v; break;
        case 'keylock': this.keylock = m.on; break;
        case 'seek': this.pos = m.p; this.seq = m.seq; this.cut(); break;
        case 'shift': this.pos = Math.max(0, this.pos + m.d); this.seq = m.seq; this.cut(); break;
        case 'scratch':
          if (m.on && !this.scr) this.target = this.pos;
          this.scr = m.on; break;
        case 'move': this.target = Math.max(0, Math.min(this.n - 1, this.target + m.d)); break;
        case 'loop':
          this.loop = m.s == null ? null : { s: m.s, e: m.e };
          break;
      }
    }
    cut() { this.jump = true; this.grains = false; }
    wrap(k) {
      const l = this.loop;
      return l && k >= l.e && k < l.e + 4 * H ? l.s + ((k - l.e) % (l.e - l.s)) : k;
    }
    at(ch, k) { k = Math.floor(this.wrap(k)); return k >= 0 && k < this.n ? ch[k] : 0; }
    hermite(ch, p) {
      const k = Math.floor(p), f = p - k;
      const b = k >= 0 && k < this.n ? ch[k] : 0;
      if (f === 0) return b;
      const a = k > 0 ? ch[k - 1] || 0 : 0, c = ch[k + 1] || 0, d = ch[k + 2] || 0;
      const c1 = (c - a) / 2, c2 = a - 2.5 * b + 2 * c - d / 2, c3 = (d - a) / 2 + 1.5 * (b - c);
      return ((c3 * f + c2) * f + c1) * f + b;
    }
    // Busca cerca de `base` el trozo que mejor continúa la onda que ya suena.
    bestStart(ref, base) {
      for (let i = 0; i < REFERENCE; i++) this.reference[i] = this.monoAt(ref + i * STRIDE);
      for (let i = 0; i < this.candidates.length; i++) this.candidates[i] = this.monoAt(base - MARGIN + i);
      let best = 0, bs = this.score(MARGIN);
      for (let d = -SEARCH; d <= SEARCH; d += 6) { const s = this.score(MARGIN + d); if (s > bs) { bs = s; best = d; } }
      const mid = best;
      for (let d = mid - FINE; d <= mid + FINE; d++) { const s = this.score(MARGIN + d); if (s > bs) { bs = s; best = d; } }
      return base + best;
    }
    monoAt(k) {
      k = Math.floor(this.wrap(k));
      return k >= 0 && k < this.n ? this.L[k] + this.R[k] : 0;
    }
    score(offset) {
      let xy = 0, yy = 1e-9;
      for (let i = 0; i < REFERENCE; i++, offset += STRIDE) {
        const y = this.candidates[offset]; xy += this.reference[i] * y; yy += y * y;
      }
      return xy / Math.sqrt(yy);
    }
    report(length) {
      this.port.postMessage({ t: 'pos', p: this.pos, v: this.v, at: currentTime + length / sampleRate, seq: this.seq });
    }
    process(_, outputs) {
      const [oL, oR] = outputs[0];
      if (!this.L) return true;
      if (!this.playing && !this.scr && this.v === 0 && this.silent && !this.jump &&
          (!this.loop || this.pos < this.loop.e) && Math.max(Math.abs(this.oL), Math.abs(this.oR)) < 1e-10) {
        if (!this.idle) {
          this.idle = true; this.oL = this.oR = this.lL = this.lR = 0;
          this.report(oL.length);
        }
        return true;
      }
      this.idle = false;
      for (let j = 0; j < oL.length; j++) {
        const tv = this.scr ? Math.max(-10, Math.min(10, (this.target - this.pos) / 800))
          : this.playing ? this.rate : 0;
        this.v += (tv - this.v) * (this.scr ? 0.005 : 0.02);
        if (!this.scr && Math.abs(tv - this.v) < 1e-4) this.v = tv;

        let l = 0, r = 0;
        const silent = this.v === 0 || (this.scr && Math.abs(this.v) < 1e-3);
        if (silent !== this.silent) { this.silent = silent; this.jump = true; }
        if (!silent) {
          const g = this.keylock && !this.scr && this.playing && this.v === this.rate && Math.abs(this.v - 1) > 5e-4;
          if (g !== this.grains) {
            this.grains = g; this.jump = true;
            this.gC = Math.floor(this.pos); this.gP = this.gC - H; this.i = 0;
          }
          if (g) {
            if (this.i >= H) {
              this.gP = this.gC;
              this.gC = this.bestStart(this.gP + H, Math.floor(this.pos));
              this.i = 0;
            }
            const w = crossfadeWindow[this.i], p = this.gP + H + this.i, c = this.gC + this.i;
            l = this.at(this.L, p) * (1 - w) + this.at(this.L, c) * w;
            r = this.at(this.R, p) * (1 - w) + this.at(this.R, c) * w;
            this.i++;
          } else {
            l = this.hermite(this.L, this.pos); r = this.hermite(this.R, this.pos);
          }
        }
        // Anti-clic: absorbe cualquier salto brusco con una caída corta.
        if (this.jump) { this.oL = this.lL - l; this.oR = this.lR - r; this.jump = false; }
        l += this.oL; r += this.oR; this.oL *= 0.992; this.oR *= 0.992;
        oL[j] = this.lL = l; oR[j] = this.lR = r;

        this.pos += this.v;
        const lp = this.loop;
        if (lp && !this.scr && this.pos >= lp.e) {
          this.pos = lp.s + ((this.pos - lp.s) % (lp.e - lp.s));
          if (!this.grains) this.jump = true;
        }
        if (this.pos < 0) this.pos = 0;
        if (this.pos >= this.n && this.playing && !this.scr) {
          this.pos = this.n; this.playing = false; this.port.postMessage({ t: 'end', seq: this.seq });
        }
      }
      if (currentFrame % 512 === 0) this.report(oL.length);
      return true;
    }
  }
  registerProcessor('hz404-deck', DeckProcessor);
}
