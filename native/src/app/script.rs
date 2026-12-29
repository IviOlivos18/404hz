//! Comandos para las teclas: `deck 1 play`, `loop 4 & effect_active 1`, `play ? stop : play`, `loop_roll 1/2`.
//! Un comando es una palabra y sus valores. Se encadenan con `&`, se eligen con `? :` y se agrupan con paréntesis.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Arg { Num(f64), /// Con signo: suma o resta a lo que hay.
    Move(f64), Pct(f64), MovePct(f64), Ms(f64), MoveMs(f64), On, Off, Word(String) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who { Active, Other, One(usize), All }
#[derive(Clone, Debug, PartialEq)]
pub struct Act { pub who: Who, pub verb: &'static str, pub args: Vec<Arg>, /// Solo mientras se mantiene la tecla.
    pub hold: bool, /// Comparación, para las condiciones: mayor (verdadero) o menor que un tanto por uno.
    pub than: Option<(bool, f64)> }
#[derive(Clone, Debug, PartialEq)]
pub enum Node { Do(Act), If(Act, bool, Vec<Node>, Vec<Node>) }
/// Lo que hay que deshacer al soltar la tecla.
#[derive(Clone, Debug)]
pub enum Undo { Cue(usize), Bend(usize), Roll(usize), Pad(usize, usize), Value(String, f32), Amount(usize, usize, f32), Tempo(usize, f32), Flip(Act, usize) }

/// Qué valores admite cada comando.
#[derive(Clone, Copy, PartialEq)]
enum Kind { /// Ninguno.
    Plain, /// Encendido o apagado: sin nada cambia, o `on` / `off`. Sirve como condición.
    Switch, /// `50%` o `+5%`. Sirve como condición con `>` y `<`.
    Level, /// Un número de 1 a n.
    Pick(usize), /// Número o fracción de pulsos, con o sin signo.
    Beats, /// Número con signo, de uno en uno.
    Step, /// Un texto entre comillas.
    Text, /// Lo comprueba cada uno.
    Own }
use Kind::*;
/// (comando, valores, grupo, ejemplo, qué hace)
const VERBS: [(&str, Kind, &str, &str, &str); 67] = [
    ("play_pause", Switch, "Reproducción", "play_pause", "Reproduce o pausa"),
    ("play", Plain, "Reproducción", "deck 1 play", "Reproduce; si ya suena, no hace nada. Como condición: ¿está sonando?"),
    ("pause", Plain, "Reproducción", "pause", "Pausa donde va"),
    ("stop", Plain, "Reproducción", "stop", "Para y vuelve al cue; otra vez, recorre los hot cues"),
    ("cue", Plain, "Reproducción", "cue", "Botón Cue: vuelve al punto; en pausa lo marca o lo hace sonar mientras se mantiene"),
    ("set_cue", Plain, "Reproducción", "set_cue", "Marca el cue donde va la canción"),
    ("goto_cue", Plain, "Reproducción", "goto_cue", "Salta al cue sin parar"),
    ("goto_start", Plain, "Reproducción", "goto_start", "Va al principio"),
    ("goto", Own, "Reproducción", "goto 50%", "Va a un punto de la canción: goto 50%, goto 30000ms, goto +5000ms"),
    ("beatjump", Beats, "Reproducción", "beatjump +4", "Salta pulsos hacia delante o hacia atrás"),
    ("load", Plain, "Reproducción", "deck 2 load", "Carga la pista elegida"),
    ("loaded", Plain, "Reproducción", "loaded ? play : load", "Condición: ¿hay canción en el plato?"),
    ("double", Plain, "Reproducción", "deck 1 double", "Copia este plato en el otro, en el mismo punto"),
    ("hot_cue", Pick(8), "Hot cues", "hot_cue 1", "Salta al hot cue; si está vacío, lo guarda. Como condición: ¿está guardado?"),
    ("set_hot_cue", Pick(8), "Hot cues", "set_hot_cue 1", "Guarda el hot cue aquí aunque ya hubiera otro"),
    ("delete_cue", Pick(8), "Hot cues", "delete_cue 1", "Borra el hot cue"),
    ("loop", Own, "Loops", "loop 4", "Loop de esos pulsos (loop 1/2, loop 8); solo «loop» usa el tamaño elegido; loop off sale"),
    ("loop_half", Plain, "Loops", "loop_half", "Loop a la mitad"),
    ("loop_double", Plain, "Loops", "loop_double", "Loop al doble"),
    ("loop_in", Plain, "Loops", "loop_in", "Marca dónde empieza el loop"),
    ("loop_out", Plain, "Loops", "loop_out", "Termina el loop aquí, o sale de él"),
    ("loop_exit", Plain, "Loops", "loop_exit", "Sale del loop"),
    ("reloop", Plain, "Loops", "reloop", "Vuelve al último loop, o sale"),
    ("loop_roll", Beats, "Loops", "loop_roll 1/4", "Repite mientras se mantiene; al soltar sigue donde iría la canción"),
    ("sync", Switch, "Tempo", "sync", "Iguala el tempo con el otro plato"),
    ("pitch", Own, "Tempo", "pitch +0.2%", "Tempo: pitch +0.2% lo mueve, pitch 103% lo fija"),
    ("pitch_reset", Plain, "Tempo", "pitch_reset", "Vuelve poco a poco al tempo original"),
    ("pitch_bend", Own, "Tempo", "pitch_bend +4%", "Acelera o frena mientras se mantiene; en pausa mueve un cuarto de pulso"),
    ("pitch_range", Own, "Tempo", "pitch_range 16%", "Recorrido del tempo: 8%, 16% o 50%"),
    ("key_lock", Switch, "Tempo", "key_lock", "Mantiene el tono al cambiar el tempo"),
    ("volume", Level, "Mezcla", "volume 100%", "Volumen del plato"),
    ("gain", Level, "Mezcla", "gain +2%", "Ganancia"),
    ("eq_low", Level, "Mezcla", "eq_low 0% while_pressed", "Graves (50% es el centro)"),
    ("eq_mid", Level, "Mezcla", "eq_mid 50%", "Medios"),
    ("eq_high", Level, "Mezcla", "eq_high 50%", "Agudos"),
    ("filter", Level, "Mezcla", "filter 50%", "Filtro (50% es sin filtro)"),
    ("pfl", Switch, "Mezcla", "deck 1 pfl", "Oír el plato en los audífonos"),
    ("pfl_switch", Plain, "Mezcla", "pfl_switch", "Pasa la preescucha al otro plato"),
    ("crossfader", Level, "Mezcla", "crossfader 50%", "Crossfader: 0% es A, 100% es B"),
    ("master_volume", Level, "Mezcla", "master_volume -2%", "Volumen general"),
    ("headphone_volume", Level, "Mezcla", "headphone_volume +2%", "Volumen de los audífonos"),
    ("headphone_mix", Level, "Mezcla", "headphone_mix 50%", "Mezcla Cue/Master de los audífonos"),
    ("mix_next", Plain, "Mezcla", "mix_next", "Mezcla ya hacia el otro plato"),
    ("effect_active", Own, "Efectos", "effect_active 1", "Enciende o apaga el efecto 1, 2 o 3 (effect_active 2 on)"),
    ("effect_select", Own, "Efectos", "effect_select 1 'Eco'", "Elige el efecto por su nombre, o el siguiente con +1"),
    ("effect_slider", Own, "Efectos", "effect_slider 1 70%", "Fuerza del efecto"),
    ("effect_beats", Own, "Efectos", "effect_beats 1 1/2", "Duración del efecto en pulsos"),
    ("video_effect", Text, "Efectos", "video_effect 'Mosaico'", "Pone o quita un efecto en el vídeo"),
    ("pad", Pick(8), "Pads y sampler", "deck 1 pad 1", "Pulsa ese pad del plato, según su página"),
    ("pad_page", Own, "Pads y sampler", "pad_page +1", "Página de pads: +1, -1 o su nombre ('Sampler')"),
    ("sampler_play", Pick(8), "Pads y sampler", "sampler_play 1", "Dispara un sonido del sampler"),
    ("sampler_stop", Plain, "Pads y sampler", "sampler_stop", "Calla el sampler"),
    ("sampler_bank", Step, "Pads y sampler", "sampler_bank +1", "Cambia de banco de sonidos"),
    ("sampler_volume", Level, "Pads y sampler", "sampler_volume 70%", "Volumen del sampler"),
    ("switch_deck", Plain, "Aplicación", "switch_deck", "Cambia de plato activo"),
    ("select", Plain, "Aplicación", "deck 2 select", "Hace activo ese plato"),
    ("browser_scroll", Step, "Aplicación", "browser_scroll +1", "Baja o sube por las canciones"),
    ("browser_folder", Step, "Aplicación", "browser_folder +1", "Carpeta siguiente o anterior"),
    ("browser_back", Plain, "Aplicación", "browser_back", "Vuelve a la última carpeta"),
    ("search", Own, "Aplicación", "search 'cumbia'", "Va al buscador, o busca ese texto"),
    ("automix", Switch, "Aplicación", "automix", "Inicia o detiene Automix"),
    ("automix_add", Plain, "Aplicación", "automix_add", "Añade a Automix la pista elegida"),
    ("karaoke", Switch, "Aplicación", "karaoke", "Inicia o detiene el karaoke"),
    ("record", Switch, "Aplicación", "record", "Graba o termina de grabar"),
    ("sideview", Own, "Aplicación", "sideview 'karaoke'", "Panel lateral: +1, -1 o su nombre"),
    ("show", Text, "Aplicación", "show 'teclas'", "Abre o cierra 'teclas', 'ajustes' o 'calendario'"),
    ("nothing", Plain, "Aplicación", "play ? nothing : load", "No hace nada; útil en las condiciones"),
];
/// Otras formas de escribir lo mismo.
const ALIAS: [(&str, &str); 14] = [("play_stop", "play_pause"), ("hotcue", "hot_cue"), ("cue_stop", "cue"), ("beatlock", "sync"), ("level", "volume"), ("keylock", "key_lock"), ("master_tempo", "key_lock"), ("bend", "pitch_bend"), ("jump", "beatjump"), ("slicer", "loop_roll"), ("effect", "effect_active"), ("fx", "effect_active"), ("rec", "record"), ("headphone_crossfader", "headphone_mix")];
/// Los que siguen actuando si la tecla se deja pulsada.
const REPEAT: [&str; 14] = ["beatjump", "pitch", "volume", "gain", "eq_low", "eq_mid", "eq_high", "filter", "crossfader", "master_volume", "headphone_volume", "headphone_mix", "browser_scroll", "browser_folder"];

#[derive(Clone, Debug, PartialEq)]
enum Tok { Word(String), Text(String), Sign(char) }
fn tokens(s: &str) -> Result<Vec<Tok>, String> {
    let mut v = vec![]; let mut it = s.chars().peekable();
    while let Some(c) = it.next() { match c {
        c if c.is_whitespace() => {} '&' | '?' | ':' | '(' | ')' | '>' | '<' => { if c == '&' && it.peek() == Some(&'&') { it.next(); } v.push(Tok::Sign(c)); }
        '\'' | '"' => { let mut t = String::new(); loop { match it.next() { Some(x) if x == c => break, Some(x) => t.push(x), None => return Err("Falta cerrar las comillas".into()) } } v.push(Tok::Text(t)); }
        c => { let mut t = c.to_string(); while let Some(x) = it.peek().filter(|x| !x.is_whitespace() && !"&?:()<>'\"".contains(**x)) { t.push(*x); it.next(); } v.push(Tok::Word(t.to_lowercase())); }
    } } Ok(v)
}
fn number(s: &str) -> Option<Arg> {
    let sign = s.starts_with(['+', '-']); let (k, body) = (if s.starts_with('-') { -1.0 } else { 1.0 }, s.trim_start_matches(['+', '-'])); let num = |t: &str| t.parse::<f64>().ok().filter(|x| x.is_finite() && t.starts_with(|c: char| c.is_ascii_digit() || c == '.'));
    if let Some(t) = body.strip_suffix('%') { let x = num(t)? * k / 100.0; return Some(if sign { Arg::MovePct(x) } else { Arg::Pct(x) }); } if let Some(t) = body.strip_suffix("ms") { let x = num(t)? * k; return Some(if sign { Arg::MoveMs(x) } else { Arg::Ms(x) }); }
    let x = match body.split_once('/') { Some((a, b)) => num(a)? / num(b).filter(|b| *b > 0.0)?, None => num(body)? } * k; Some(if sign { Arg::Move(x) } else { Arg::Num(x) })
}
fn verb(s: &str) -> Option<&'static (&'static str, Kind, &'static str, &'static str, &'static str)> { let s = ALIAS.iter().find(|a| a.0 == s).map_or(s, |a| a.1); VERBS.iter().find(|v| v.0 == s) }
/// El comando que más se parece a lo escrito.
fn like(s: &str) -> Option<&'static str> {
    let far = |a: &str, b: &str| { let b: Vec<char> = b.chars().collect(); let mut row: Vec<usize> = (0..=b.len()).collect(); for (i, x) in a.chars().enumerate() { let mut old = row[0]; row[0] = i + 1; for j in 0..b.len() { let k = (old + (x != b[j]) as usize).min(row[j] + 1).min(row[j + 1] + 1); old = row[j + 1]; row[j + 1] = k; } } row[b.len()] };
    VERBS.iter().map(|v| v.0).chain(ALIAS.iter().map(|a| a.0)).map(|v| (if s.len() > 2 && v.contains(s) { 1 } else { far(s, v) }, v)).min().filter(|x| x.0 <= 2.max(s.len() / 3)).map(|x| x.1)
}
struct Read { t: Vec<Tok>, i: usize, deep: usize }
impl Read {
    fn sign(&mut self, c: char) -> bool { let y = self.t.get(self.i) == Some(&Tok::Sign(c)); self.i += y as usize; y }
    fn chain(&mut self) -> Result<Vec<Node>, String> {
        self.deep += 1; if self.deep > 24 { return Err("Demasiadas condiciones, una dentro de otra".into()); }
        let mut v = vec![]; loop { if self.sign('(') { let l = self.chain()?; if !self.sign(')') { return Err("Falta cerrar un paréntesis".into()); } v.extend(l); } else { v.push(self.item()?); } if !self.sign('&') { break; } } self.deep -= 1; Ok(v)
    }
    fn item(&mut self) -> Result<Node, String> {
        let not = self.t.get(self.i) == Some(&Tok::Word("not".into())); self.i += not as usize; let a = self.act()?;
        if self.sign('?') { let k = VERBS.iter().find(|v| v.0 == a.verb).unwrap().1; if a.than.is_none() && !matches!(k, Switch) && !["play", "loaded", "loop", "hot_cue", "effect_active"].contains(&a.verb) { return Err(if k == Level { format!("Para usar «{}» como condición compáralo: {} > 50% ? … : …", a.verb, a.verb) } else { format!("«{}» no sirve como condición", a.verb) }); }
            let yes = self.chain()?; let no = if self.sign(':') { self.chain()? } else { vec![] }; return Ok(Node::If(a, not, yes, no)); }
        if a.than.is_some() || not { return Err("Falta «?» después de la condición".into()); } if a.verb == "loaded" { return Err("«loaded» solo sirve como condición: loaded ? play : load".into()); }
        if matches!(VERBS.iter().find(|v| v.0 == a.verb).unwrap().1, Level) && a.args.is_empty() { return Err(format!("A «{}» le falta un valor: {} 50% o {} +5%", a.verb, a.verb, a.verb)); } Ok(Node::Do(a))
    }
    fn act(&mut self) -> Result<Act, String> {
        let word = |s: &Self| match s.t.get(s.i) { Some(Tok::Word(w)) => Some(w.clone()), _ => None }; let mut who = Who::Active;
        if word(self).as_deref() == Some("deck") { self.i += 1; who = match word(self).as_deref() { Some("1" | "a" | "left") => Who::One(0), Some("2" | "b" | "right") => Who::One(1), Some("active" | "default") => Who::Active, Some("other") => Who::Other, Some("all") => Who::All, _ => return Err("Después de «deck» va 1, 2, active, other o all".into()) }; self.i += 1; }
        let Some(w) = word(self) else { return Err(match self.t.get(self.i) { Some(Tok::Sign(c)) => format!("Falta un comando antes de «{c}»"), Some(Tok::Text(_)) => "Un texto entre comillas va después de su comando".into(), _ => "Falta un comando".into() }) }; self.i += 1;
        let Some(v) = verb(&w) else { return Err(match like(&w) { Some(s) => format!("No existe «{w}». ¿Querías decir «{s}»?"), None => format!("No existe el comando «{w}»") }) };
        let (mut args, mut hold) = (vec![], false);
        loop { match self.t.get(self.i) { Some(Tok::Text(t)) => args.push(Arg::Word(t.clone())), Some(Tok::Word(x)) => match x.as_str() { "while_pressed" => hold = true, "on" | "yes" => args.push(Arg::On), "off" | "no" => args.push(Arg::Off), "toggle" => {} x => match number(x) { Some(n) => args.push(n), None if verb(x).is_some() || x == "deck" => return Err(format!("Falta «&» antes de «{x}»")), None => args.push(Arg::Word(x.into())) } }, _ => break } self.i += 1; }
        let mut than = None; for (c, more) in [('>', true), ('<', false)] { if self.sign(c) { let Some(Arg::Pct(p)) = word(self).as_deref().and_then(number) else { return Err(format!("Después de «{c}» va un valor, como 50%")) }; if v.1 != Level { return Err(format!("«{}» no se puede comparar", v.0)); } self.i += 1; than = Some((more, p)); } }
        let a = Act { who, verb: v.0, args, hold, than }; check(&a, v.1, v.3)?; Ok(a)
    }
}
/// Los valores de cada comando, antes de guardarlo: así una tecla nunca falla en mitad de una mezcla.
fn check(a: &Act, k: Kind, example: &str) -> Result<(), String> {
    use Arg::*; let slot = |x: &Arg| matches!(x, Num(n) if [1.0, 2.0, 3.0].contains(n)); let beats = |b: f64| (1.0 / 32.0..=64.0).contains(&b); let g = a.args.as_slice();
    let ok = match k {
        Plain => g.is_empty(), Switch => matches!(g, [] | [On] | [Off]), Level => matches!(g, [Pct(p)] if (0.0..=1.0).contains(p)) || matches!(g, [MovePct(p)] if p.abs() <= 1.0) || g.is_empty(), Pick(n) => matches!(g, [Num(x)] if x.fract() == 0.0 && *x >= 1.0 && *x <= n as f64), Step => matches!(g, [Move(x)] if x.fract() == 0.0 && *x != 0.0 && x.abs() <= 100.0), Text => matches!(g, [Word(_)]),
        Beats => matches!(g, [Num(x)] if beats(*x)) || a.verb == "beatjump" && matches!(g, [Move(x)] if beats(x.abs())),
        Own => match a.verb { "goto" => matches!(g, [Pct(p)] if (0.0..=1.0).contains(p)) || matches!(g, [Ms(_) | MoveMs(_)]), "loop" => matches!(g, [] | [On] | [Off]) || matches!(g, [Num(b)] if beats(*b)), "pitch" => matches!(g, [Pct(p)] if (0.5..=1.5).contains(p)) || matches!(g, [MovePct(p)] if p.abs() <= 0.5), "pitch_bend" => matches!(g, [MovePct(p)] if *p != 0.0 && p.abs() <= 0.2), "pitch_range" => matches!(g, [Pct(p)] if [0.08, 0.16, 0.5].iter().any(|r| (r - p).abs() < 1e-9)),
            "effect_active" => matches!(g, [] | [On] | [Off]) || matches!(g, [n] | [n, On] | [n, Off] if slot(n)), "effect_select" => matches!(g, [n, Move(x)] if slot(n) && x.fract() == 0.0) || matches!(g, [n, Word(w)] if slot(n) && effect(w).is_some()), "effect_slider" => matches!(g, [n, Pct(p)] if slot(n) && (0.0..=1.0).contains(p)) || matches!(g, [n, MovePct(_)] if slot(n)), "effect_beats" => matches!(g, [n, Num(b)] if slot(n) && beats(*b)),
            "pad_page" => matches!(g, [Move(x)] if x.fract() == 0.0) || matches!(g, [Word(w)] if place(&super::tools::PAGES, w).is_some()), "sideview" => matches!(g, [Move(x)] if x.fract() == 0.0) || matches!(g, [Word(w)] if place(&super::panels::TABS, w).is_some()), "search" => matches!(g, [] | [Word(_)]), _ => false },
    };
    if !ok || a.verb == "show" && !matches!(g, [Word(w)] if ["teclas", "ajustes", "calendario"].contains(&w.as_str())) { return Err(format!("Así no se usa «{}». Ejemplo: {example}", a.verb)); }
    if a.hold && !(matches!(k, Switch) || matches!(k, Level) || matches!(a.verb, "loop" | "effect_active" | "effect_slider" | "pitch" | "loop_roll" | "pitch_bend" | "cue" | "pad")) { return Err(format!("«{}» no se puede usar con while_pressed", a.verb)); } Ok(())
}
fn plain(s: &str) -> String { s.trim().to_lowercase().chars().map(|c| match c { 'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' => 'u', c => c }).collect() }
fn place(l: &[&str], w: &str) -> Option<usize> { l.iter().position(|x| plain(x) == plain(w)) }
fn effect(w: &str) -> Option<usize> { FxKind::ALL.iter().position(|k| plain(k.1) == plain(w)) }

pub fn parse(s: &str) -> Result<Vec<Node>, String> {
    if s.chars().count() > 600 { return Err("Es demasiado largo".into()); } let mut r = Read { t: tokens(s)?, i: 0, deep: 0 }; if r.t.is_empty() { return Err("Escribe un comando".into()); } let v = r.chain()?;
    match r.t.get(r.i) { None => Ok(v), Some(Tok::Sign(c)) => Err(format!("Sobra «{c}»")), Some(_) => Err("Falta «&» entre los comandos".into()) }
}
pub fn repeats(s: &str) -> bool { fn all(l: &[Node]) -> bool { l.iter().all(|n| matches!(n, Node::Do(a) if !a.hold && REPEAT.contains(&a.verb) && (a.verb == "beatjump" || a.args.iter().any(|x| matches!(x, Arg::Move(_) | Arg::MovePct(_)))))) } parse(s).is_ok_and(|l| all(&l)) }
/// El comando equivalente a cada acción de la lista.
pub fn of(id: &str) -> String {
    let (pre, k) = match id.split_once(['!', '.']) { Some(("A", k)) => ("deck 1 ", k), Some(("B", k)) => ("deck 2 ", k), Some((_, k)) => ("", k), None => ("", "") };
    if !k.is_empty() { let s = match k { "loop4" => "loop 4".into(), "half" => "loop_half".into(), "double" => "loop_double".into(), "slow" => "pitch_bend -4%".into(), "fast" => "pitch_bend +4%".into(), "down" => "pitch -0.2%".into(), "up" => "pitch +0.2%".into(), "reset" => "pitch_reset".into(), "keylock" => "key_lock".into(), "fx" => "effect_active 1".into(), "page" => "pad_page +1".into(), "play" => "play_pause".into(), "back" => "beatjump -1".into(), "fwd" => "beatjump +1".into(), "back4" => "beatjump -4".into(), "fwd4" => "beatjump +4".into(), _ => if let Some(n) = k.strip_prefix("pad") { format!("pad {n}") } else if let Some(n) = k.strip_prefix("hc") { format!("hot_cue {n}") } else { k.to_string() } }; return format!("{pre}{s}"); }
    match id { "deck" => "switch_deck", "xf-" => "crossfader -4%", "xf+" => "crossfader +4%", "both+" => "deck all pitch +0.2%", "both-" => "deck all pitch -0.2%", "mix" => "mix_next", "rec" => "record", "pfl" => "pfl_switch", "list-" => "browser_folder -1", "list+" => "browser_folder +1", "listBack" => "browser_back", "row-" => "browser_scroll -1", "row+" => "browser_scroll +1", "focus" => "search", "tab" => "sideview +1", "agenda" => "show 'calendario'", "keys" => "show 'teclas'", "settings" => "show 'ajustes'", _ => return id.strip_prefix("pad").map_or(id.into(), |n| format!("sampler_play {n}")) }.into()
}
/// Cómo se guarda lo que escribe el usuario: si ya existe esa acción, la de siempre; si no, el texto con «=» delante.
pub fn keep(s: &str) -> String { let s = s.split_whitespace().collect::<Vec<_>>().join(" "); super::keys::actions().into_iter().find(|a| of(&a.0) == s).map_or(format!("={s}"), |a| a.0) }
/// Mando que mueve cada comando de nivel.
fn dial(verb: &str, d: usize) -> Option<String> { let n = ["A", "B"][d]; Some(match verb { "crossfader" => "xfader".into(), "master_volume" => "master".into(), "headphone_volume" => "cuevol".into(), "headphone_mix" => "cuemix".into(), "sampler_volume" => "sampvol".into(), "volume" => format!("{n}.vol"), "gain" => format!("{n}.gain"), "eq_low" => format!("{n}.low"), "eq_mid" => format!("{n}.mid"), "eq_high" => format!("{n}.high"), "filter" => format!("{n}.filter"), _ => return None }) }
fn slot_of(a: &Act) -> usize { a.args.iter().find_map(|x| if let Arg::Num(n) = x { Some(*n as usize) } else { None }).unwrap_or(1).clamp(1, 3) - 1 }

impl App {
    fn decks_of(&self, w: Who) -> Vec<usize> { match w { Who::Active => vec![self.active], Who::Other => vec![1 - self.active], Who::One(d) => vec![d], Who::All => vec![0, 1] } }
    /// Ejecuta el texto al pulsar. Devuelve lo que habrá que deshacer al soltar.
    pub fn script(&mut self, s: &str, ctx: &egui::Context) -> Vec<Undo> { let mut undo = vec![]; match parse(s) { Ok(l) => self.script_run(&l, ctx, &mut undo), Err(e) => self.status = e } undo }
    fn script_run(&mut self, l: &[Node], ctx: &egui::Context, undo: &mut Vec<Undo>) {
        for n in l { match n { Node::Do(a) => { let mut decks = self.decks_of(a.who); /* Lo que es de toda la app, una sola vez. */ if a.who == Who::All && (dial(a.verb, 0).is_some_and(|x| !x.contains('.')) || VERBS.iter().any(|v| v.0 == a.verb && v.2 == "Aplicación")) { decks.truncate(1); } for d in decks { self.script_act(a, d, ctx, undo); } }
            Node::If(a, not, yes, no) => { let is = self.decks_of(a.who).into_iter().all(|d| self.script_is(a, d)); self.script_run(if is != *not { yes } else { no }, ctx, undo); } } }
    }
    /// ¿Se cumple? También dice si un interruptor está encendido.
    fn script_is(&self, a: &Act, d: usize) -> bool {
        if let Some((more, p)) = a.than { let v = dial(a.verb, d).and_then(|i| self.ctl(&i)).unwrap_or(0.0) as f64; return if more { v > p } else { v < p }; }
        let on = match a.verb { "play" | "play_pause" => self.playing(d), "loaded" => self.decks[d].track.is_some(), "sync" => self.decks[d].sync, "key_lock" => self.decks[d].keylock, "pfl" => self.decks[d].pfl, "automix" => self.x.auto.on, "karaoke" => self.x.p.karaoke, "record" => self.rec.is_some(), "effect_active" => self.slot(d, slot_of(a)).on,
            "loop" => self.sh.deck[d].loop_s.get() >= 0.0 && a.args.iter().all(|x| !matches!(x, Arg::Num(b) if self.decks[d].lp != Some(*b))), "hot_cue" => matches!(a.args[0], Arg::Num(n) if self.decks[d].track.as_ref().is_some_and(|t| t.cues[n as usize - 1].is_some())), _ => false };
        if a.args.contains(&Arg::Off) { !on } else { on }
    }
    fn flip(&mut self, verb: &str, d: usize, slot: usize) {
        match verb { "play_pause" => self.play(d), "sync" => self.sync(d), "key_lock" => self.press(["A.keylock", "B.keylock"][d], true), "pfl" => self.press(["A.pfl", "B.pfl"][d], true), "automix" => { let on = !self.x.auto.on; self.automix(on); } "karaoke" => { let on = !self.x.p.karaoke; self.karaoke(on); } "record" => self.record(), "effect_active" => { let mut f = self.slot(d, slot); f.on ^= true; self.set_slot(d, slot, f); } _ => {} }
    }
    fn script_act(&mut self, a: &Act, d: usize, ctx: &egui::Context, undo: &mut Vec<Undo>) {
        use Arg::*; let n = ["A", "B"][d]; let first = a.args.first().cloned(); let num = match first { Some(Num(x) | Move(x)) => x, _ => 0.0 }; let i = (num as usize).saturating_sub(1).min(7); let loaded = self.decks[d].track.is_some();
        if let Some(id) = dial(a.verb, d) { let was = self.ctl(&id).unwrap_or(0.5); if a.hold { undo.push(Undo::Value(id.clone(), was)); } self.set_ctl(&id, match first { Some(Pct(p)) => p as f32, Some(MovePct(p)) => was + p as f32, _ => was }); return; }
        if matches!(a.verb, "play_pause" | "sync" | "key_lock" | "pfl" | "automix" | "karaoke" | "record" | "effect_active") {
            let q = Act { args: a.args.iter().filter(|x| matches!(x, Num(_))).cloned().collect(), ..a.clone() }; let on = self.script_is(&q, d); let want = if a.args.contains(&On) { true } else if a.args.contains(&Off) { false } else { !on }; if want != on { self.flip(a.verb, d, slot_of(a)); if a.hold { undo.push(Undo::Flip(q, d)); } } return;
        }
        match a.verb {
            "play" => if !self.playing(d) { self.play(d); }, "pause" => if self.playing(d) { self.play(d); }, "stop" => self.stop_key(d), "cue" => { self.cue_down(d); undo.push(Undo::Cue(d)); }
            "set_cue" => if loaded { self.decks[d].cue = self.pos(d); self.status = "Punto cue guardado".into(); }, "goto_cue" => if loaded { let c = self.decks[d].cue; self.send(Cmd::Seek(d, c)); }, "goto_start" => if loaded { self.send(Cmd::Seek(d, 0.0)); },
            "goto" => if loaded { let to = match first { Some(Pct(p)) => p * self.decks[d].n, Some(Ms(t)) => t / 1000.0 * self.sr, Some(MoveMs(t)) => self.pos(d) + t / 1000.0 * self.sr, _ => return }; self.send(Cmd::Seek(d, to.max(0.0))); },
            "beatjump" => self.jump(d, num), "load" => self.load_sel(d), "double" => if loaded { self.double(d); }, "hot_cue" => if loaded { self.hotcue(d, i); }, "set_hot_cue" => if loaded { if let Some(t) = &mut self.decks[d].track { t.cues[i] = None; } self.hotcue(d, i); }, "delete_cue" => if let Some(t) = &mut self.decks[d].track { t.cues[i] = None; self.keep(d); },
            "loop" => { let live = self.sh.deck[d].loop_s.get() >= 0.0; match first { Some(Off) => if live { self.end_loop(d); }, Some(On) if live => {} Some(Num(b)) => { if a.hold && self.decks[d].lp != Some(b) { undo.push(Undo::Flip(a.clone(), d)); } self.set_loop(d, b); } _ if live => self.end_loop(d), _ => { let b = self.x.loop_size[d]; self.set_loop(d, b); if a.hold { undo.push(Undo::Flip(a.clone(), d)); } } } }
            "loop_half" => self.loop_key(d, 0.5), "loop_double" => self.loop_key(d, 2.0), "loop_in" => self.loop_in(d), "loop_out" => self.loop_out(d), "loop_exit" => if self.sh.deck[d].loop_s.get() >= 0.0 { self.end_loop(d); }, "reloop" => self.reloop(d),
            "loop_roll" => if loaded { self.roll(d, num); undo.push(Undo::Roll(d)); }, "pitch" => match first { Some(MovePct(p)) => { if a.hold { undo.push(Undo::Tempo(d, self.pitch_now(d))); } self.nudge(d, p); } Some(Pct(p)) => { if a.hold { undo.push(Undo::Tempo(d, self.pitch_now(d))); } let v = (p - 1.0) / self.decks[d].range * 0.5 + 0.5; self.set_pitch(d, v as f32); } _ => {} },
            "pitch_reset" => { let p = self.pitch_now(d); self.set_pitch(d, p); self.glide(d); } "pitch_bend" => if let Some(MovePct(p)) = first { if self.playing(d) { self.send(Cmd::Hold(d, p)); undo.push(Undo::Bend(d)); } else { self.jump(d, p.signum() / 4.0); } },
            "pitch_range" => if let Some(Pct(p)) = first { let real = (self.pitch_now(d) as f64 * 2.0 - 1.0) * self.decks[d].range; let sync = self.decks[d].sync; self.decks[d].range = p; if !sync { self.set_pitch(d, ((real / p).clamp(-1.0, 1.0) * 0.5 + 0.5) as f32); } self.status = format!("Tempo del plato {n}: ±{:.0} %", p * 100.0); },
            "pfl_switch" => self.pfl_switch(), "mix_next" => self.mix_now(),
            "effect_select" => { let s = slot_of(a); let mut f = self.slot(d, s); let l = FxKind::ALL; let at = match a.args.get(1) { Some(Word(w)) => effect(w).unwrap_or(0), Some(Move(x)) => (l.iter().position(|k| k.0 == f.kind).unwrap_or(0) as i64 + *x as i64).rem_euclid(l.len() as i64) as usize, _ => return }; if f.kind != l[at].0 { f.on = false; } f.kind = l[at].0; self.set_slot(d, s, f); self.status = format!("Plato {n}: {}", l[at].1); }
            "effect_slider" => { let s = slot_of(a); let mut f = self.slot(d, s); if a.hold { undo.push(Undo::Amount(d, s, f.amt)); } f.amt = match a.args.get(1) { Some(Pct(p)) => *p as f32, Some(MovePct(p)) => f.amt + *p as f32, _ => return }.clamp(0.0, 1.0); self.set_slot(d, s, f); }
            "effect_beats" => if let Some(Num(b)) = a.args.get(1) { let s = slot_of(a); let mut f = self.slot(d, s); f.beats = *b as f32; self.set_slot(d, s, f); },
            "video_effect" => if let Some(Word(w)) = &first { match self.video_effects().into_iter().find(|e| plain(e) == plain(w)) { Some(e) => self.use_fx(&e), None => self.status = format!("No tienes el efecto de vídeo «{w}»") } },
            "pad" => { self.pad_press(d, i, true); undo.push(Undo::Pad(d, i)); } "pad_page" => { let l = super::tools::PAGES; self.x.page[d] = match &first { Some(Word(w)) => place(&l, w).unwrap_or(0), _ => (self.x.page[d] as i64 + num as i64).rem_euclid(l.len() as i64) as usize }; self.status = format!("Pads del plato {n}: {}", l[self.x.page[d]].to_lowercase()); }
            "sampler_play" => self.pad(i), "sampler_stop" => self.send(Cmd::StopPads), "sampler_bank" => self.banks(num as isize), "switch_deck" => self.active = 1 - self.active, "select" => self.active = d, "browser_scroll" => self.step(num as isize), "browser_folder" => self.folder_step(num as isize), "browser_back" => if let Some(f) = self.x.last.clone() { self.go(f); },
            "search" => match &first { Some(Word(w)) => { if self.x.yt_open { self.x.yt.query = w.clone(); } else { self.search = w.clone(); self.scroll = true; } } _ => self.search_key(ctx) }, "automix_add" => if let Some(t) = self.sel.clone().and_then(|p| self.known(&p)) { self.enqueue(vec![t]); },
            "sideview" => { let l = super::panels::TABS; self.x.side = match &first { Some(Word(w)) => place(&l, w).unwrap_or(0), _ => (self.x.side as i64 + num as i64).rem_euclid(l.len() as i64) as usize }; } "show" => if let Some(Word(w)) = &first { match w.as_str() { "calendario" => self.x.agenda.open ^= true, "ajustes" => self.settings ^= true, _ => self.show_keys() } }, _ => {}
        }
    }
    pub fn script_undo(&mut self, l: Vec<Undo>) {
        for u in l.into_iter().rev() { match u { Undo::Cue(d) => self.cue_up(d), Undo::Bend(d) => self.send(Cmd::Hold(d, 0.0)), Undo::Roll(d) => { self.decks[d].lp = None; self.send(Cmd::Roll(d, None)); } Undo::Pad(d, i) => self.pad_press(d, i, false), Undo::Value(i, v) => self.set_ctl(&i, v), Undo::Tempo(d, v) => self.set_pitch(d, v), Undo::Amount(d, s, v) => { let mut f = self.slot(d, s); f.amt = v; self.set_slot(d, s, f); }
            Undo::Flip(a, d) => if a.verb == "loop" { if self.sh.deck[d].loop_s.get() >= 0.0 || self.decks[d].lp.is_some() { self.end_loop(d); } } else { self.flip(a.verb, d, slot_of(&a)); } } }
    }

    // ---- Pantalla ----
    /// Escribir un comando, probarlo y darle una tecla.
    pub fn script_editor(&mut self, ui: &mut Ui) {
        let text = &mut self.x.cmd; let e = ui.add(TextEdit::singleline(text).id(id("comando")).font(egui::TextStyle::Monospace).char_limit(600).hint_text("Escribe un comando: deck 1 play & loop 4").desired_width(f32::INFINITY)); let s = text.trim().to_string(); let good = parse(&s);
        ui.horizontal(|ui| { ui.set_min_height(30.0); let save = keep(&s); let learning = self.x.learn_key.as_deref() == Some(save.as_str());
            if ui.add_enabled(good.is_ok(), egui::Button::new(if learning { "Pulsa una tecla…" } else { "Asignar tecla" })).clicked() { self.x.learn_key = (!learning).then_some(save); self.x.key_note = if learning { String::new() } else { "Pulsa la combinación para este comando. Esc cancela.".into() }; e.surrender_focus(); }
            if ui.add_enabled(good.is_ok(), egui::Button::new("Probar")).on_hover_text("Lo ejecuta ahora, como una pulsación corta").clicked() { let c = ui.ctx().clone(); let u = self.script(&s, &c); self.script_undo(u); }
            if s.is_empty() { ui.weak("Une varios con &. Elige con ? y :"); } else { match &good { Ok(_) => ui.colored_label(pal().col[1], "Comando correcto"), Err(e) => ui.colored_label(pal().hot, e) }; } });
    }
    /// Todos los comandos, con ejemplo. Un clic lo pone en el editor.
    pub fn script_help(&mut self, ui: &mut Ui) {
        let q = plain(&self.x.key_find); egui::ScrollArea::vertical().id_salt("comandos").auto_shrink(false).show(ui, |ui| { ui.set_width(ui.available_width() - 8.0);
            if q.is_empty() { super::config::group(ui, "Cómo se combinan", |ui| for (s, t) in [("deck 1 play", "En un plato: 1, 2, active, other o all. Sin «deck», el plato activo"), ("sync & play", "Varios a la vez"), ("play ? stop : play", "Si se cumple, lo primero; si no, lo segundo"), ("not loaded ? load : play_pause", "«not» le da la vuelta a la condición"), ("crossfader > 50% ? deck 2 stop : deck 1 stop", "Los niveles se comparan con > y <"), ("effect_active 1 while_pressed", "Solo mientras se mantiene la tecla"), ("volume +5%", "Con signo suma o resta; sin signo fija el valor")] { self.script_row(ui, s, t); }); }
            let mut head = ""; for (v, _, g, ex, t) in &VERBS { if !q.is_empty() && !plain(v).contains(&q) && !plain(t).contains(&q) && !plain(g).contains(&q) { continue; } if *g != head { head = g; ui.add_space(6.0); ui.label(egui::RichText::new(*g).font(bold(11.5)).color(pal().dim)); } self.script_row(ui, ex, t); } });
    }
    fn script_row(&mut self, ui: &mut Ui, ex: &str, t: &str) {
        ui.horizontal(|ui| { let w = 250.0; if ui.add_sized([w, 24.0], egui::Button::new(egui::RichText::new(ex).monospace().size(11.0)).truncate()).on_hover_text("Ponerlo en el editor").clicked() { let c = self.x.cmd.trim(); self.x.cmd = if c.is_empty() || !c.ends_with(['&', '?', ':']) { ex.into() } else { format!("{c} {ex}") }; } ui.add(egui::Label::new(egui::RichText::new(t).color(pal().dim)).wrap()); });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_action_and_example_is_a_command() { for (id, ..) in super::super::keys::actions() { let s = of(&id); assert!(parse(&s).is_ok(), "{id}: {s}: {:?}", parse(&s)); assert_eq!(keep(&s), id, "{s}"); } for v in &VERBS { assert!(parse(v.3).is_ok(), "{}: {:?}", v.3, parse(v.3)); assert!(parse(v.3).is_ok_and(|_| v.3.contains(v.0)), "{}", v.0); } for a in &ALIAS { assert!(verb(a.0).is_some(), "{}", a.0); } }
    #[test] fn reads_chains_and_conditions() {
        let l = parse("deck 2 loop 1/2 & play ? stop & cue : (deck other play & sync)").unwrap(); assert_eq!(l.len(), 2); let Node::Do(a) = &l[0] else { panic!() }; assert_eq!((a.who, a.verb, &a.args[..]), (Who::One(1), "loop", &[Arg::Num(0.5)][..])); let Node::If(c, false, yes, no) = &l[1] else { panic!() }; assert_eq!((c.verb, yes.len(), no.len()), ("play", 2, 2));
        for s in ["VOLUME +5%", "crossfader > 50% ? deck 2 stop : deck 1 stop", "not loaded ? load : play_pause", "effect_select 1 'eco'", "goto -5000ms", "eq_low 0% while_pressed", "play ? loop ? loop_exit : loop 4 : load"] { assert!(parse(s).is_ok(), "{s}: {:?}", parse(s)); }
    }
    #[test] fn explains_mistakes() {
        for (s, w) in [("", "Escribe"), ("plai", "«play»"), ("deck 3 play", "deck"), ("play loop 4", "&"), ("hot_cue 9", "Ejemplo"), ("volume", "falta un valor"), ("volume ? play", "compáralo"), ("play &", "Falta un comando"), ("(play", "paréntesis"), ("play )", "Sobra"), ("search 'a", "comillas"), ("load while_pressed", "while_pressed"), ("loop 1/0", "Ejemplo"), ("pitch nan%", "Ejemplo"), ("load ? play", "condición")] { let e = parse(s).unwrap_err(); assert!(e.contains(w), "{s}: {e}"); }
        assert!(parse(&"(".repeat(599)).is_err() && parse(&"play ? ".repeat(80)).is_err());
    }
    #[test] fn only_moves_repeat() { for (s, y) in [("beatjump +1", true), ("volume +2% & deck 2 volume -2%", true), ("volume 50%", false), ("play_pause", false), ("pitch +0.2%", true), ("load", false)] { assert_eq!(repeats(s), y, "{s}"); } }
}
