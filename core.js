// Puente con el motor en Rust (core/): abre, remuestrea y analiza audio en un proceso aparte.
const { protocol } = require('electron'), { spawn } = require('node:child_process'), { Readable } = require('node:stream'), fs = require('node:fs'), os = require('node:os'), path = require('node:path');
const exe = `hz404-core${process.platform === 'win32' ? '.exe' : ''}`;
const bin = [path.join(process.resourcesPath || '', 'core', exe), path.join(__dirname, 'core', 'target', 'release', exe)].find((f) => fs.existsSync(f));
protocol.registerSchemesAsPrivileged([{ scheme: 'hz404', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true, stream: true } }]);
const reply = (body, status = 200) => new Response(body, { status, headers: { 'access-control-allow-origin': '*' } });
// hz404://core/?sr=48000&ext=mp3&mode=pcm|scan|both, con el archivo en el cuerpo
async function run(req) {
  const q = new URL(req.url).searchParams, sr = +q.get('sr'), ext = (q.get('ext') || '').replace(/[^a-z0-9]/gi, '').slice(0, 5), mode = q.get('mode');
  if (!bin || req.method !== 'POST' || !Number.isInteger(sr) || !['pcm', 'scan', 'both'].includes(mode)) return reply('no disponible', 503);
  const data = Buffer.from(await req.arrayBuffer()), p = spawn(bin, [String(sr), ext, mode], { windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
  if (mode === 'scan') try { os.setPriority(p.pid, 10); } catch { /* sin permiso: sigue igual */ }
  let err = ''; p.stderr.on('data', (d) => { if (err.length < 500) err += d; }); p.stdin.on('error', () => {}); p.stdin.end(data);
  // Se espera al primer dato: si el motor no puede con el archivo, la app usa el método de siempre.
  const ok = await new Promise((r) => { p.stdout.once('readable', () => r(p.stdout.readableLength > 0)); p.once('error', () => r(false)); p.once('close', () => r(false)); });
  return ok ? reply(Readable.toWeb(p.stdout)) : reply(err || 'el motor no pudo abrirlo', 422);
}
module.exports = { start: () => protocol.handle('hz404', (r) => run(r).catch((e) => reply(e.message, 500))) };
