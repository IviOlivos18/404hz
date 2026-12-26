// Chromium en Linux solo ofrece 2 canales por salida. Con PipeWire o PulseAudio creamos dos salidas
// estéreo sobre la tarjeta del controlador: canales 1-2 y canales 3-4. Se retiran al cerrar.
const { execFile, execFileSync } = require('node:child_process');
const OUT = '404Hz-Altavoces', CUE = '404Hz-Audifonos'; let modules = [];
const env = { ...process.env, LC_ALL: 'C.UTF-8' };
const pactl = (...a) => new Promise((res, rej) => execFile('pactl', a, { env, timeout: 4000, maxBuffer: 1 << 24 }, (e, o) => (e ? rej(e) : res(o.trim()))));
async function release() { const m = modules; modules = []; for (const id of m) await pactl('unload-module', id).catch(() => {}); }
async function clean() { // restos de un cierre inesperado
  for (const l of (await pactl('list', 'short', 'modules')).split('\n')) if (/sink_name=hz404_(out|cue)\b/.test(l)) await pactl('unload-module', l.split('\t')[0]).catch(() => {});
}
async function split(label) {
  await release(); await clean();
  const sinks = JSON.parse(await pactl('-f', 'json', 'list', 'sinks')), def = label ? null : await pactl('get-default-sink');
  const s = sinks.find((x) => (label ? x.description === label : x.name === def)); if (!s) return null;
  const map = s.channel_map.split(','); if (map.length < 4) return null;
  const add = async (name, desc, pair) => modules.push(await pactl('load-module', 'module-remap-sink', `sink_name=${name}`, `master=${s.name}`, 'channels=2', 'channel_map=front-left,front-right', `master_channel_map=${pair.join(',')}`, 'remix=no', `sink_properties=device.description=${desc}`));
  try { await add('hz404_out', OUT, map.slice(0, 2)); await add('hz404_cue', CUE, map.slice(2, 4)); } catch (e) { await release(); throw e; }
  return { out: OUT, cue: CUE };
}
function releaseSync() { for (const id of modules) { try { execFileSync('pactl', ['unload-module', id], { timeout: 2000 }); } catch { /* ya no existe */ } } modules = []; }
module.exports = { split, release, releaseSync };
