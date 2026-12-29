const { contextBridge, ipcRenderer } = require('electron');
// Linux: separa una tarjeta de 4 canales en altavoces y audífonos.
if (process.platform === 'linux') contextBridge.exposeInMainWorld('hzAudio', {
  split: (label) => ipcRenderer.invoke('audio:split', String(label)), release: () => ipcRenderer.invoke('audio:release'),
});
contextBridge.exposeInMainWorld('hzHost', {
  cpu: () => ipcRenderer.invoke('app:cpu'),
  openList: () => ipcRenderer.invoke('src:open'), readTrack: (f) => ipcRenderer.invoke('src:read', String(f)),
  ytVersion: (bin) => ipcRenderer.invoke('yt:version', String(bin)), ytSearch: (bin, q, start) => ipcRenderer.invoke('yt:search', String(bin), String(q), Number(start) || 0),
  catSearch: (s, q) => ipcRenderer.invoke('cat:search', String(s), String(q)), catAlbum: (s, id) => ipcRenderer.invoke('cat:album', String(s), String(id)), catFetch: (s, id, f) => ipcRenderer.invoke('cat:fetch', String(s), String(id), String(f)),
  diskRoots: () => ipcRenderer.invoke('disk:roots'), diskList: (p) => ipcRenderer.invoke('disk:list', String(p)), diskRead: (p) => ipcRenderer.invoke('disk:read', String(p)), diskAdd: () => ipcRenderer.invoke('disk:add'), diskRemove: (p) => ipcRenderer.invoke('disk:remove', String(p)),
  phoneStart: () => ipcRenderer.invoke('phone:start'), phoneStop: () => ipcRenderer.invoke('phone:stop'), phonePush: (t, d) => ipcRenderer.send('phone:push', t, d), onPhone: (f) => ipcRenderer.on('phone:cmd', (_, l) => f(l)),
});
