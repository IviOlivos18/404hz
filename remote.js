// Mando desde el teléfono: servidor local que solo existe mientras está activado. Cada sesión usa una clave nueva.
const http = require('node:http'), fs = require('node:fs'), path = require('node:path'), os = require('node:os'), crypto = require('node:crypto');
let server = null, token = '', clients = new Set(), last = {}, onCmd = () => {};
const good = (k) => { const a = Buffer.from(String(k || '')), b = Buffer.from(token); return a.length === b.length && crypto.timingSafeEqual(a, b); };
const lan = () => Object.entries(os.networkInterfaces()).flatMap(([n, l]) => l.map((i) => ({ n, ...i }))).filter((i) => i.family === 'IPv4' && !i.internal && !/^(docker|br-|veth|virbr|tun|tap|tailscale|wg)/.test(i.n)).map((i) => i.address).sort((a, b) => /^(192\.168|10)\./.test(b) - /^(192\.168|10)\./.test(a));
function handle(req, res) {
  const u = new URL(req.url, 'http://x'), head = { 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff', 'Referrer-Policy': 'no-referrer' };
  if (!good(u.searchParams.get('k'))) { res.writeHead(403, { ...head, 'Content-Type': 'text/plain; charset=utf-8' }); return res.end('Escanea de nuevo el código QR de 404 Hz.'); }
  if (req.method === 'GET' && u.pathname === '/') { res.writeHead(200, { ...head, 'Content-Type': 'text/html; charset=utf-8' }); return res.end(fs.readFileSync(path.join(__dirname, 'remote.html'))); }
  if (req.method === 'GET' && u.pathname === '/events') {
    res.writeHead(200, { ...head, 'Content-Type': 'text/event-stream' }); clients.add(res); for (const [t, d] of Object.entries(last)) res.write(`event: ${t}\ndata: ${d}\n\n`); onCmd([{ t: 'hello', n: clients.size }]);
    return req.on('close', () => { clients.delete(res); onCmd([{ t: 'gone', n: clients.size }]); });
  }
  if (req.method === 'POST' && u.pathname === '/cmd') {
    let b = ''; req.on('data', (c) => { b += c; if (b.length > 16384) req.destroy(); });
    return req.on('end', () => { try { const l = JSON.parse(b); if (Array.isArray(l)) onCmd(l.slice(0, 200)); res.writeHead(204, head); } catch { res.writeHead(400, head); } res.end(); });
  }
  res.writeHead(404, head); res.end();
}
async function start(cb) {
  onCmd = cb; if (!server) {
    token = crypto.randomBytes(12).toString('base64url'); const s = http.createServer(handle); s.keepAliveTimeout = 30000;
    const listen = (port) => new Promise((ok, no) => { s.once('error', no); s.listen(port, '0.0.0.0', () => { s.off('error', no); ok(); }); }); await listen(8787).catch(() => listen(0)); server = s;
  }
  const ips = lan(), port = server.address().port, urls = ips.map((i) => `http://${i}:${port}/?k=${token}`);
  return { urls, port, token, qr: urls[0] ? await require('qrcode').toDataURL(urls[0], { margin: 2, width: 280 }) : '' };
}
function push(type, data) { last[type] = JSON.stringify(data); for (const c of clients) c.write(`event: ${type}\ndata: ${last[type]}\n\n`); }
function stop() { for (const c of clients) c.end(); clients.clear(); server?.close(); server?.closeAllConnections?.(); server = null; last = {}; }
module.exports = { start, push, stop };
