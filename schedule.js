// Agenda: hace algo a una fecha y hora mientras la app está abierta.
// Evento: { id, day: 'AAAA-MM-DD', time: 'HH:MM', repeat: no | day | week, act, v, text, done: última vez que tocó }
let events = readSaved('hz404.events', []), calDay = '', calMonth = null, eventId = null;
const ACTS = { note: 'Mostrar un aviso', track: 'Reproducir una pista', list: 'Automix con una lista', rec: 'Empezar a grabar', stop: 'Terminar la grabación' }, REPEATS = { no: 'Una vez', day: 'Cada día', week: 'Cada semana' };
const two = (n) => String(n).padStart(2, '0'), dayKey = (d) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`, dayOf = (k) => { const [y, m, d] = k.split('-').map(Number); return new Date(y, m - 1, d); };
const falls = (e, k) => k === e.day || (k > e.day && (e.repeat === 'day' || (e.repeat === 'week' && dayOf(k).getDay() === dayOf(e.day).getDay())));
const saveEvents = () => { keep('hz404.events', events); paintAgenda(); };
const describe = (e) => (e.act === 'note' ? e.text || 'Aviso' : e.act === 'track' ? tracks.find((t) => t.id === e.v)?.title || 'Pista que ya no está' : e.act === 'list' ? `Automix: ${e.v}` : ACTS[e.act]);
function alarm(text) { $('#alarm span').textContent = text; $('#alarm').hidden = false; }

async function runEvent(e) {
  const fail = (why) => alarm(`${e.time} · No se pudo hacer "${describe(e)}": ${why}`);
  if (e.act === 'note') return alarm(`${e.time} · ${e.text || 'Aviso'}`); if (sandbox) return fail('Sandbox está abierto'); ctx.resume();
  if (e.act === 'rec' || e.act === 'stop') { if (vrec) return fail('hay una grabación de vídeo en marcha'); if (!!recAt !== (e.act === 'rec')) $('[data-btn=rec]').click(); return status(ACTS[e.act]); }
  if (e.act === 'list') { const l = tracks.filter((t) => t.lists?.includes(e.v)); if (!l.length) return fail('la lista está vacía'); sideLists.queue = l.map((t) => t.id); saveSideLists(); setAutomix(true, true); return status(`Automix con ${e.v}`); }
  const t = tracks.find((x) => x.id === e.v), live = D.filter((d) => d.playing); if (!t) return fail('la pista ya no está'); if (live.length > 1) return fail('los dos platos están sonando');
  if (auto.on) setAutomix(false); const d = live[0] ? other(live[0]) : xf.v > 0.5 ? decks.B : decks.A; if (!(await load(d, t))) return fail('no se pudo abrir'); if (live[0]?.playing) mixNow(); else { xf.set(d === decks.A ? 0 : 1); d.play(true); paintDeck(d); } status(`Programado: ${t.title}`);
}
function checkEvents(now = new Date()) { // con un minuto de margen; lo que tocaba con la app cerrada no se hace tarde
  const k = dayKey(now), hm = `${two(now.getHours())}:${two(now.getMinutes())}`;
  for (const e of [...events]) if (e.time === hm && falls(e, k) && e.done !== k) { e.done = k; saveEvents(); runEvent(e).catch((x) => alarm(`${e.time} · ${describe(e)}: ${x.message}`)); }
}

function paintAgenda() {
  const today = dayKey(new Date()); $('#sched-btn').classList.toggle('has', events.some((e) => falls(e, today) && e.done !== today && e.time >= `${two(new Date().getHours())}:${two(new Date().getMinutes())}`)); if (!$('#agenda').open) return;
  const y = calMonth.getFullYear(), m = calMonth.getMonth(), lead = (new Date(y, m, 1).getDay() + 6) % 7, days = new Date(y, m + 1, 0).getDate(); $('#calname').textContent = calMonth.toLocaleDateString('es', { month: 'long', year: 'numeric' });
  $('#calgrid').replaceChildren(...['L', 'M', 'X', 'J', 'V', 'S', 'D'].map((x) => make('span', { textContent: x })), ...Array.from({ length: lead }, () => make('i')), ...Array.from({ length: days }, (_, i) => {
    const k = dayKey(new Date(y, m, i + 1)), n = events.filter((e) => falls(e, k)).length, b = make('button', { textContent: i + 1, onclick: () => { calDay = k; paintAgenda(); } }); b.setAttribute('aria-label', `${dayOf(k).toLocaleDateString('es', { day: 'numeric', month: 'long' })}${n ? `, ${n} ${n === 1 ? 'evento' : 'eventos'}` : ''}`); b.classList.toggle('on', k === calDay); b.classList.toggle('today', k === today); b.classList.toggle('has', n > 0); return b;
  }));
  $('#calday').textContent = dayOf(calDay).toLocaleDateString('es', { weekday: 'long', day: 'numeric', month: 'long' }); const l = events.filter((e) => falls(e, calDay)).sort((a, b) => a.time.localeCompare(b.time));
  $('#evlist').replaceChildren(...(l.length ? l.map((e) => make('li', {}, make('b', { textContent: e.time }), make('span', { textContent: describe(e), title: describe(e) }), make('small', { textContent: e.repeat === 'no' ? (e.done ? 'Hecho' : '') : REPEATS[e.repeat] }), make('button', { textContent: 'Editar', onclick: () => editEvent(e) }), make('button', { textContent: 'Quitar', onclick: () => { events = events.filter((x) => x !== e); if (eventId === e.id) editEvent(null); saveEvents(); } }))) : [make('li', { className: 'none', textContent: 'Nada programado este día' })]));
}
function paintEventForm(v) {
  const a = $('#evact').value, lists = allLists(); $('#evtext').hidden = a !== 'note'; $('#evwhat').hidden = !['track', 'list'].includes(a);
  if (a === 'track') options($('#evwhat'), [...tracks].sort((x, y) => x.title.localeCompare(y.title, 'es')).map((t) => [t.id, [t.title, t.artist].filter(Boolean).join(' · ')]), v ?? sel); if (a === 'list') options($('#evwhat'), lists.length ? lists.map((l) => [l, l]) : [['', 'Aún no tienes listas']], v);
}
function editEvent(e) { eventId = e?.id || null; const d = new Date(Date.now() + 36e5); $('#evtime').value = e?.time || `${two(d.getHours())}:00`; $('#evact').value = e?.act || 'note'; $('#evrepeat').value = e?.repeat || 'no'; $('#evtext').value = e?.text || ''; paintEventForm(e?.v); $('#evsave').textContent = e ? 'Guardar cambios' : 'Programar'; $('#evnote').textContent = ''; }
function openAgenda() { const n = new Date(); calDay = dayKey(n); calMonth = new Date(n.getFullYear(), n.getMonth(), 1); $('#agenda').showModal(); editEvent(null); paintAgenda(); }
options($('#evact'), Object.entries(ACTS), 'note'); options($('#evrepeat'), Object.entries(REPEATS), 'no'); $('#evact').onchange = () => paintEventForm();
$('#sched-btn').onclick = openAgenda; $('#alarm button').onclick = () => { $('#alarm').hidden = true; };
for (const [id, k] of [['#calprev', -1], ['#calnext', 1]]) $(id).onclick = () => { calMonth = new Date(calMonth.getFullYear(), calMonth.getMonth() + k, 1); paintAgenda(); };
$('#evform').onsubmit = (x) => {
  x.preventDefault(); const act = $('#evact').value, v = $('#evwhat').hidden ? '' : $('#evwhat').value, time = $('#evtime').value, repeat = $('#evrepeat').value, old = events.find((e) => e.id === eventId), n = new Date(); if (!time) return; if (['track', 'list'].includes(act) && !v) { $('#evnote').textContent = 'Elige primero qué debe sonar.'; return; }
  const day = old && old.repeat !== 'no' && falls(old, calDay) ? old.day : calDay; if (repeat === 'no' && `${day} ${time}` < `${dayKey(n)} ${two(n.getHours())}:${two(n.getMinutes())}`) { $('#evnote').textContent = 'Esa hora ya pasó.'; return; }
  const e = { id: old?.id || `e${Date.now()}`, day, time, repeat, act, v, text: $('#evtext').value.trim() }; events = [...events.filter((y) => y !== old), e]; editEvent(null); saveEvents(); $('#evnote').textContent = `Programado a las ${time}. La app debe estar abierta a esa hora.`;
};
setInterval(checkEvents, 1000); setInterval(paintAgenda, 60000); paintAgenda();
