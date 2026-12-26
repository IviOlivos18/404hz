// Biblioteca: persiste metadatos y audio en IndexedDB; lee etiquetas ID3v2.
const Library = (() => {
  const open = new Promise((res, rej) => {
    const r = indexedDB.open('hz404', 1);
    r.onupgradeneeded = () => { r.result.createObjectStore('meta', { keyPath: 'id' }); r.result.createObjectStore('audio'); };
    r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error);
  });
  const run = async (store, mode, fn) => {
    const tx = (await open).transaction(store, mode), rq = fn(tx.objectStore(store));
    return new Promise((res, rej) => { tx.oncomplete = () => res(rq.result); tx.onerror = tx.onabort = () => rej(tx.error); });
  };
  async function tags(file) {
    const out = {};
    try {
      const b = new Uint8Array(await file.slice(0, 262144).arrayBuffer());
      if (b[0] === 0x49 && b[1] === 0x44 && b[2] === 0x33) {
        const v = b[3], syn = (o) => (b[o] << 21) | (b[o + 1] << 14) | (b[o + 2] << 7) | b[o + 3];
        const end = Math.min(b.length, 10 + syn(6));
        for (let o = 10; v >= 3 && o + 10 < end && b[o];) {
          const id = String.fromCharCode(...b.slice(o, o + 4)), size = v === 4 ? syn(o + 4) : ((b[o + 4] << 24) | (b[o + 5] << 16) | (b[o + 6] << 8) | b[o + 7]) >>> 0;
          if (id === 'TIT2' || id === 'TPE1') {
            const enc = ['windows-1252', 'utf-16', 'utf-16be', 'utf-8'][b[o + 10]] || 'utf-8';
            out[id === 'TIT2' ? 'title' : 'artist'] = new TextDecoder(enc).decode(b.slice(o + 11, o + 10 + size)).split('\0')[0].trim();
          }
          o += 10 + size;
        }
      }
    } catch { /* sin etiquetas legibles: se usa el nombre del archivo */ }
    const base = file.name.replace(/\.[^.]+$/, ''), m = base.match(/^(.+?) - (.+)$/);
    out.title ||= m ? m[2] : base; out.artist ||= m ? m[1] : '';
    return out;
  }
  return {
    tags, all: () => run('meta', 'readonly', (s) => s.getAll()), save: (t) => run('meta', 'readwrite', (s) => s.put(t)),
    audio: (id) => run('audio', 'readonly', (s) => s.get(id)), saveAudio: (id, f) => run('audio', 'readwrite', (s) => s.put(f, id)),
    removeAudio: (id) => run('audio', 'readwrite', (s) => s.delete(id)),
    remove: async (id) => { await run('meta', 'readwrite', (s) => s.delete(id)); await run('audio', 'readwrite', (s) => s.delete(id)); },
  };
})();
