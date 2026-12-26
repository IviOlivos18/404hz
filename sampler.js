// Sampler: packs incluidos y bancos propios con archivos o loops capturados de los platos.
// Cada pad propio: { name, key (audio en IndexedDB), mode: shot | loop | hold, vol 0-1, bpm? }
let banks = readSaved('hz404.banks', []), pack = null, packNo = 0, editPad = 0;
const MODES = { shot: 'Disparo', loop: 'Loop', hold: 'Mientras se mantiene' }, MAX_SAMPLE = 120;
const saveBanks = () => keep('hz404.banks', banks), samplePacks = () => [...Store.installed('samples'), ...banks], isBank = () => banks.includes(pack);
const packById = (id) => samplePacks().find((p) => p.id === id) || Store.get('s.base');
function paintPads() { $$('#pads button').forEach((b, i) => { const p = pack.pads[i]; b.textContent = isBank() ? p?.name || 'Vacío' : p[0]; b.classList.toggle('empty', isBank() && !p); }); $('#bedit').hidden = !isBank(); }
function paintPacks() { options($('#pack'), samplePacks().map((p) => [p.id, p.name]), pack?.id || 's.base'); }
async function usePack(p) {
  const no = ++packNo; pack = p; localStorage.setItem('hz404.pack', p.id); paintPacks(); paintPads(); if (!banks.includes(p)) return Engine.usePads(p.pads);
  Engine.useSamples(Array(8).fill(null)); const bufs = await Promise.all(p.pads.map(async (x) => { if (!x) return null; try { return { ...x, buffer: await ctx.decodeAudioData(await (await Library.audio(x.key)).arrayBuffer()) }; } catch { status(`Falta el sonido "${x.name}"`); return null; } })); if (no === packNo) Engine.useSamples(bufs);
}
function newBank() { let n = banks.length + 1; while (banks.some((b) => b.name === `Banco ${n}`)) n++; const b = { id: `u.${Date.now()}`, name: `Banco ${n}`, pads: Array(8).fill(null) }; banks.push(b); saveBanks(); usePack(b); return b; }
function firePad(i) {
  const p = isBank() ? pack.pads[i] : null; if (isBank() && !p) return openPad(i); const d = D.find((x) => x.playing); let rate = 1, wait = 0;
  if (p?.mode === 'loop' && p.bpm && d?.track?.bpm && tempoGap(d.bpm, p.bpm) < 0.3) { let r = d.bpm / p.bpm; while (r > 1.42) r /= 2; while (r < 0.71) r *= 2; rate = r; if (quant) wait = (1 - ((d.beatPos() % 1) + 1) % 1) * 60 / d.bpm; } // entra en el siguiente pulso
  Engine.pad(i, rate, wait);
}
async function putSample(bank, i, blob, meta) {
  const buf = await ctx.decodeAudioData(await blob.arrayBuffer()); if (buf.duration > MAX_SAMPLE) throw new Error(`dura más de ${MAX_SAMPLE / 60} minutos`);
  const key = `sample:${bank.id}:${i}:${Date.now()}`, old = bank.pads[i]; await Library.saveAudio(key, blob); bank.pads[i] = { name: 'Sonido', mode: 'shot', vol: 0.8, ...(old && { mode: old.mode, vol: old.vol }), ...meta, key }; saveBanks(); if (old) Library.removeAudio(old.key).catch(() => {}); if (pack === bank) await usePack(bank);
}
async function dropFiles(i, files) { // varios archivos ocupan los pads siguientes
  const l = files.filter((f) => /^audio\//.test(f.type) || /\.(mp3|flac|wav|ogg|m4a|aac|opus|aiff?)$/i.test(f.name)); if (!l.length) return status('Suelta un archivo de audio'); const b = isBank() ? pack : newBank(); let ok = 0;
  for (const [k, f] of l.slice(0, 8 - i).entries()) { try { await putSample(b, i + k, f, { name: f.name.replace(/\.[^.]+$/, '').slice(0, 40), bpm: 0 }); ok++; } catch (e) { status(`No se pudo usar ${f.name}: ${e.message}`); } } if (ok) status(`${ok} ${ok === 1 ? 'sonido' : 'sonidos'} en ${b.name}`);
}
function wav(L, R) {
  const n = L.length, v = new DataView(new ArrayBuffer(44 + n * 4)), s = (o, t) => [...t].forEach((c, k) => v.setUint8(o + k, c.charCodeAt(0))); s(0, 'RIFF'); v.setUint32(4, 36 + n * 4, true); s(8, 'WAVEfmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 2, true); v.setUint32(24, sr, true); v.setUint32(28, sr * 4, true); v.setUint16(32, 4, true); v.setUint16(34, 16, true); s(36, 'data'); v.setUint32(40, n * 4, true);
  for (let i = 0; i < n; i++) { v.setInt16(44 + i * 4, clamp(L[i], -1, 1) * 32767, true); v.setInt16(46 + i * 4, clamp(R[i], -1, 1) * 32767, true); } return new Blob([v.buffer], { type: 'audio/wav' });
}
async function capture(n, i) { // el loop activo del plato, o los próximos 4 pulsos
  const d = decks[n]; if (!d.loaded) throw new Error(`el plato ${n} está vacío`); const t = d.track, beat = d.beat, at = Math.min(d.pos, d.n - beat * 4.5), s = d.loop ? d.loop.s : t.first + Math.round((at - t.first) / beat) * beat, len = d.loop ? d.loop.e - d.loop.s : beat * 4, a = await getAudio(t), from = Math.max(0, Math.round(s)), to = Math.min(a.L.length, Math.round(s + len)); if (to - from < 200) throw new Error('no queda audio en ese punto');
  await putSample(pack, i, wav(a.L.subarray(from, to), a.R.subarray(from, to)), { name: `${t.title} ${Math.round(len / beat * 100) / 100}`.slice(0, 40), mode: 'loop', bpm: t.bpm });
}
const pnote = (t) => { $('#pnote2').textContent = t; };
function paintEdit() {
  const p = pack.pads[editPad]; $('#bname').value = pack.name; $('#pname').value = p?.name || ''; options($('#pmode'), Object.entries(MODES), p?.mode || 'shot'); $('#pvol').value = p?.vol ?? 0.8; for (const s of ['#pname', '#pmode', '#pvol', '#pplay', '#pclear']) $(s).disabled = !p; $('#pfit').textContent = p?.mode === 'loop' && p.bpm ? `Sigue el tempo del plato que suena (grabado a ${p.bpm.toFixed(1)} BPM).` : '';
  $('#pslots').replaceChildren(...pack.pads.map((x, i) => { const b = make('button', { textContent: i + 1, title: x?.name || 'Vacío', onclick: () => { editPad = i; pnote(''); paintEdit(); } }); b.classList.toggle('on', i === editPad); b.classList.toggle('empty', !x); return b; }));
}
function openPad(i) { if (!isBank()) newBank(); editPad = i; pnote(''); paintEdit(); if (!$('#padedit').open) $('#padedit').showModal(); }
function initSampler() {
  $$('#pads button').forEach((b, i) => {
    b.oncontextmenu = (e) => { e.preventDefault(); if (isBank()) openPad(i); else status('Este pack es fijo. Pulsa Nuevo banco para usar tus sonidos.'); };
    b.ondragover = (e) => { if (e.dataTransfer.types.includes('Files') && !sandbox) { e.preventDefault(); e.stopPropagation(); b.classList.add('over-drop'); } }; b.ondragleave = () => b.classList.remove('over-drop'); b.ondrop = (e) => { b.classList.remove('over-drop'); if (sandbox || !e.dataTransfer.files.length) return; e.preventDefault(); e.stopPropagation(); dropFiles(i, [...e.dataTransfer.files]); };
  });
  $('#bnew').onclick = () => { newBank(); openPad(0); }; $('#bedit').onclick = () => openPad(editPad); $('#bstop').onclick = () => Engine.stopPads();
  const work = async (fn) => { pnote('Un momento…'); try { await fn(); pnote(''); } catch (e) { pnote(`No se pudo: ${e.message}`); } paintEdit(); };
  $('#pfile').onclick = () => $('#pinput').click(); $('#pinput').onchange = (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) work(() => putSample(pack, editPad, f, { name: f.name.replace(/\.[^.]+$/, '').slice(0, 40), bpm: 0 })); };
  $('#pcapA').onclick = () => work(() => capture('A', editPad)); $('#pcapB').onclick = () => work(() => capture('B', editPad)); $('#pplay').onclick = () => { ctx.resume(); firePad(editPad); if (pack.pads[editPad]?.mode === 'hold') setTimeout(() => Engine.padUp(editPad), 1000); };
  const change = (k, v) => { const p = pack.pads[editPad]; if (!p) return; p[k] = v; saveBanks(); usePack(pack).then(paintEdit); }; $('#pname').onchange = (e) => change('name', e.target.value.trim() || 'Sonido'); $('#pmode').onchange = (e) => change('mode', e.target.value); $('#pvol').onchange = (e) => change('vol', +e.target.value);
  $('#pclear').onclick = () => { const p = pack.pads[editPad]; pack.pads[editPad] = null; saveBanks(); if (p) Library.removeAudio(p.key).catch(() => {}); usePack(pack); paintEdit(); };
  $('#bname').onchange = (e) => { pack.name = e.target.value.trim() || pack.name; saveBanks(); paintPacks(); };
  let sure = 0; $('#bdel').onclick = (e) => { if (Date.now() - sure > 4000) { sure = Date.now(); e.target.textContent = '¿Seguro? Pulsa otra vez'; setTimeout(() => { e.target.textContent = 'Borrar banco'; }, 4000); return; } sure = 0; e.target.textContent = 'Borrar banco'; const b = pack; $('#padedit').close(); banks = banks.filter((x) => x !== b); saveBanks(); b.pads.forEach((p) => p && Library.removeAudio(p.key).catch(() => {})); usePack(Store.get('s.base')); };
  setInterval(() => $$('#pads button').forEach((b, i) => b.classList.toggle('on', Engine.padOn(i))), 80);
  usePack(packById(localStorage.getItem('hz404.pack')));
}
