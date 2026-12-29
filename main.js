// Ventana de escritorio (macOS, Windows, Linux). La app en sí es la web de esta carpeta.
const { app, BrowserWindow, session, ipcMain, dialog, Menu } = require('electron');
const path = require('node:path');
const linuxAudio = process.platform === 'linux' ? require('./linux-audio') : null;
const sources = require('./sources'), phone = require('./remote'), catalogs = require('./catalogs'), disk = require('./disk'), core = require('./core');

app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');
if (!app.requestSingleInstanceLock()) app.quit();

// Chromium pide midiSysex incluso para el acceso MIDI normal.
const allowed = (p) => ['midi', 'midiSysex', 'fullscreen', 'speaker-selection'].includes(p);
function createWindow() {
  const win = new BrowserWindow({
    width: 1440, height: 900, minWidth: 1200, minHeight: 780, backgroundColor: '#171619', title: '404 Hz',
    autoHideMenuBar: true,
    webPreferences: { preload: path.join(__dirname, 'preload.js'), sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false },
  });
  // Solo se permite la ventana de salida de vídeo.
  win.webContents.setWindowOpenHandler(({ url }) => (url === 'about:blank' ? { action: 'allow', overrideBrowserWindowOptions: { backgroundColor: '#000000', autoHideMenuBar: true } } : { action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.loadFile(path.join(__dirname, 'index.html'));
}
app.whenReady().then(() => {
  core.start();
  if (process.platform !== 'darwin') Menu.setApplicationMenu(null); // si no, Alt abriría el menú en vez de mover los platos
  // 'media' solo se comprueba, para ver los nombres de las salidas; abrir el micrófono sigue denegado.
  session.defaultSession.setPermissionRequestHandler((_, p, cb) => cb(allowed(p)));
  session.defaultSession.setPermissionCheckHandler((_, p) => allowed(p) || p === 'media');
  if (linuxAudio) {
    ipcMain.handle('audio:split', (_, label) => linuxAudio.split(label));
    ipcMain.handle('audio:release', () => linuxAudio.release());
    app.on('will-quit', linuxAudio.releaseSync);
  }
  // Los errores vuelven como { error } para mostrarlos limpios en la interfaz.
  const serve = (ch, fn) => ipcMain.handle(ch, async (e, ...a) => { try { return { ok: await fn(e, ...a) }; } catch (x) { return { error: x.message }; } });
  serve('app:cpu', () => app.getAppMetrics().reduce((sum, { cpu }) => sum + cpu.percentCPUUsage, 0));
  serve('src:open', async (e) => {
    const r = await dialog.showOpenDialog(BrowserWindow.fromWebContents(e.sender), { properties: ['openFile'], filters: [{ name: 'iTunes, Apple Music o lista M3U', extensions: ['xml', 'm3u', 'm3u8'] }] });
    return r.canceled ? null : sources.readList(r.filePaths[0]);
  });
  serve('src:read', (_, f) => sources.readTrack(f));
  serve('yt:version', (_, b) => sources.version(b)); serve('yt:search', (_, b, q, start) => sources.search(b, q, Number(start) || 0));
  serve('cat:search', (_, s, q) => catalogs.search(s, q)); serve('cat:album', (_, s, id) => catalogs.album(s, id)); serve('cat:fetch', (_, s, id, f) => catalogs.fetchTrack(s, id, f));
  const place = (name, k) => { try { return { name, path: app.getPath(k) }; } catch { return { name }; } };
  const ready = disk.init(app.getPath('userData'), [place('Música', 'music'), place('Descargas', 'downloads'), place('Vídeos', 'videos'), place('Escritorio', 'desktop')]);
  serve('disk:roots', async () => { await ready; return disk.roots(); }); serve('disk:list', (_, p) => disk.list(p)); serve('disk:read', (_, p) => disk.read(p)); serve('disk:remove', (_, p) => disk.remove(p));
  serve('disk:add', async (e) => { const r = await dialog.showOpenDialog(BrowserWindow.fromWebContents(e.sender), { properties: ['openDirectory'] }); return r.canceled ? null : disk.add(r.filePaths[0]); });
  serve('phone:start', (e) => phone.start((l) => { if (!e.sender.isDestroyed()) e.sender.send('phone:cmd', l); })); serve('phone:stop', () => phone.stop());
  ipcMain.on('phone:push', (_, t, d) => { if (['state', 'lib', 'msg'].includes(t)) phone.push(t, d); });
  app.on('will-quit', phone.stop);
  createWindow();
  app.on('activate', () => { if (!BrowserWindow.getAllWindows().length) createWindow(); });
});
app.on('second-instance', () => { const w = BrowserWindow.getAllWindows()[0]; if (w) { if (w.isMinimized()) w.restore(); w.focus(); } });
app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
