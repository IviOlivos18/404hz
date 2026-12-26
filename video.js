// Vídeo: cada plato aporta un clip o un visual; el crossfader los mezcla y luego se aplican los efectos en cadena.
const Video = (() => {
  const W = 960, H = 540, canvas = document.createElement('canvas'); canvas.width = W; canvas.height = H;
  const gl = canvas.getContext('webgl', { antialias: false, alpha: false }); if (!gl) return { ok: false, canvas };
  const HEAD = `precision highp float;varying vec2 uv;uniform sampler2D tex,tex2;uniform float amt,time,beat,level,k;uniform vec2 res;uniform vec3 tint;
  vec3 src(vec2 p){return texture2D(tex,clamp(p,0.,1.)).rgb;}vec3 old(vec2 p){return texture2D(tex2,clamp(p,0.,1.)).rgb;}
  float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}`;
  const cache = new Map();
  function program(body) {
    if (cache.has(body)) return cache.get(body);
    const sh = (type, code) => { const s = gl.createShader(type); gl.shaderSource(s, code); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
    const p = gl.createProgram(); gl.attachShader(p, sh(gl.VERTEX_SHADER, 'attribute vec2 a;varying vec2 uv;void main(){uv=a*.5+.5;gl_Position=vec4(a,0,1);}'));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, `${HEAD}vec3 fx(vec2 p){${body}}void main(){gl_FragColor=vec4(clamp(fx(uv),0.,1.),1);}`)); gl.bindAttribLocation(p, 0, 'a'); gl.linkProgram(p);
    const u = {}; for (const n of ['tex', 'tex2', 'amt', 'time', 'beat', 'level', 'k', 'res', 'tint']) u[n] = gl.getUniformLocation(p, n);
    const o = { p, u }; cache.set(body, o); return o;
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  const texture = () => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); for (const [a, b] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, a, b); return t; };
  const target = () => { const t = texture(); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, W, H, 0, gl.RGBA, gl.UNSIGNED_BYTE, null); const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); return { t, f }; };
  const srcT = { A: target(), B: target() }, clipT = { A: texture(), B: texture() }; let ping = target(), pong = target(), prev = target(), spare = target(); const thumbT = target(), rawT = target();
  function pass(body, out, t1, t2, u = {}) {
    const { p, u: l } = program(body); gl.bindFramebuffer(gl.FRAMEBUFFER, out ? out.f : null); gl.viewport(0, 0, W, H); gl.useProgram(p);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, t2 || t1 || clipT.A); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, t1 || clipT.A); gl.uniform1i(l.tex, 0); gl.uniform1i(l.tex2, 1); gl.uniform2f(l.res, W, H);
    for (const n of ['amt', 'time', 'beat', 'level', 'k']) gl.uniform1f(l[n], u[n] || 0); gl.uniform3fv(l.tint, u.tint || [1, 1, 1]); gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  const COPY = 'return src(p);';
  const TRANS = {
    fade: ['Fundido', 'return mix(src(p),old(p),k);'], wipe: ['Cortina', 'return mix(src(p),old(p),smoothstep(-.03,.03,k*1.06-.03-p.x));'],
    iris: ['Iris', 'float d=length((p-.5)*vec2(1.777,1.));return mix(old(p),src(p),smoothstep(-.02,.02,d-k*1.06+.02));'], slide: ['Empuje', 'return p.x+k<1.?src(p+vec2(k,0.)):old(p+vec2(k-1.,0.));'],
    grain: ['Arena', 'float h=hash(floor(p*vec2(120.,68.)));return h<k?old(p):src(p);'], blinds: ['Persiana', 'return fract(p.y*10.)<k?old(p):src(p);'],
  };
  const st = { trans: 'fade', visual: { A: 'v.swell', B: 'v.orbit' }, fx: new Map(), active: false, link: true, x: 0.5, deck: { A: { id: 'mirror', on: false, amt: 0.6 }, B: { id: 'mirror', on: false, amt: 0.6 } }, go: null };
  const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);

  function attach(d, blob, noImage) { detach(d); const v = document.createElement('video'); Object.assign(v, { muted: true, playsInline: true, preload: 'auto', src: URL.createObjectURL(blob) }); d.clip = v; v.onloadeddata = () => { if (!v.videoWidth && d.clip === v) noImage?.(); }; v.onerror = () => { if (d.clip === v) noImage?.(); }; }
  function detach(d) { if (d.clip) { d.clip.pause(); URL.revokeObjectURL(d.clip.src); d.clip.removeAttribute('src'); d.clip = null; } }
  function follow(d, sr) { // el vídeo persigue al audio
    const v = d.clip; if (!v || v.readyState < 1) return; const t = Math.min(d.pos / sr, v.duration - 0.05), e = t - v.currentTime, run = d.playing && !d.scratching;
    if (run) { if (v.paused) v.play().catch(() => {}); if (Math.abs(e) > 0.2) { if (!v.seeking) v.currentTime = t; } else v.playbackRate = Math.max(0.25, Math.min(4, d.rate + e * 0.8)); }
    else { if (!v.paused) v.pause(); if (Math.abs(e) > 0.03 && !v.seeking) v.currentTime = t; }
  }
  const info = (d, tint) => ({ time: performance.now() / 1000 % 3600, beat: d.loaded ? ((d.beatPos() % 1) + 1) % 1 : 1, level: Math.min(1, d.lv || 0), tint: rgb(tint) });
  function source(d, tint) {
    const u = info(d, tint), v = d.clip, f = st.deck[d.name], item = f.on && Store.get(f.id), out = item ? rawT : srcT[d.name];
    if (v && v.readyState >= 2 && v.videoWidth) {
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, clipT[d.name]); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, v); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      pass('vec2 s=vec2(max(1.,1.7778/k),max(1.,k/1.7778));vec2 q=(p-.5)*s+.5;return src(q)*step(0.,q.x)*step(q.x,1.)*step(0.,q.y)*step(q.y,1.);', out, clipT[d.name], null, { k: v.videoWidth / v.videoHeight || 1.7778 });
    } else pass((Store.get(st.visual[d.name]) || Store.get('v.swell')).glsl, out, null, null, u);
    if (item) { pass(item.glsl, spare, rawT.t, srcT[d.name].t, { ...u, amt: f.amt }); [srcT[d.name], spare] = [spare, srcT[d.name]]; }
  }
  function render(decks, x, cols, sr) {
    if (!st.active) {
      for (const { clip } of Object.values(decks)) if (clip && !clip.paused) clip.pause();
      return;
    }
    for (const d of Object.values(decks)) { follow(d, sr); source(d, cols[d.name]); }
    if (st.go) { const q = Math.min(1, (performance.now() - st.go.t) / 2000); st.x = st.go.a + (st.go.b - st.go.a) * q; if (q === 1) st.go = null; }
    const { A, B } = decks, k = !st.link ? st.x : !B.loaded ? 0 : !A.loaded ? 1 : x, lead = k > 0.5 ? B : A, u = info(lead, cols[lead.name]);
    pass(TRANS[st.trans][1], ping, srcT.A.t, srcT.B.t, { k });
    for (const [id, f] of st.fx) if (f.on) { pass(Store.get(id).glsl, pong, ping.t, prev.t, { ...u, amt: f.amt }); [ping, pong] = [pong, ping]; }
    pass(COPY, null, ping.t); [prev, ping] = [ping, prev];
  }
  // Copia los monitores pequeños del mezclador. Debe llamarse justo después de render().
  function monitors(a, b, out) {
    const copy = (c) => c.getContext('2d').drawImage(canvas, 0, 0, c.width, c.height); copy(out);
    pass(COPY, null, srcT.A.t); copy(a); pass(COPY, null, srcT.B.t); copy(b); pass(COPY, null, prev.t);
  }
  // Miniatura real: el visual base pasado por el efecto.
  function thumb(item, c, cols) {
    const u = { time: 7.3, beat: 0.15, level: 0.5, amt: 0.65, tint: rgb(cols.A) };
    if (item.kind === 'visual') pass(item.glsl, null, null, null, u);
    else { pass(Store.get('v.swell').glsl, thumbT, null, null, u); pass(item.glsl, null, thumbT.t, thumbT.t, u); }
    c.getContext('2d').drawImage(canvas, 0, 0, c.width, c.height);
  }
  let win = null;
  function output() {
    if (win && !win.closed) { win.focus(); return true; } win = open('about:blank', 'hz404-salida', 'popup,width=960,height=540'); if (!win) return false;
    const doc = win.document; doc.title = '404 Hz · Salida de vídeo'; doc.body.style.cssText = 'margin:0;background:#000;overflow:hidden'; const v = doc.createElement('video');
    v.muted = true; v.autoplay = true; v.style.cssText = 'width:100vw;height:100vh;object-fit:contain'; v.srcObject = canvas.captureStream(60); doc.body.append(v); v.ondblclick = () => (doc.fullscreenElement ? doc.exitFullscreen() : v.requestFullscreen()); return true;
  }
  return { ok: true, canvas, st, TRANS, attach, detach, render, monitors, thumb, output, get outputOpen() { return !!win && !win.closed; }, stream: () => canvas.captureStream(30) };
})();
