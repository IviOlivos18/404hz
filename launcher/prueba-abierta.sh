#!/bin/bash
# Prueba qué pasa si 404 Hz está abierta al actualizar.
T=$(mktemp -d); R=$(cd "$(dirname "$0")/.." && pwd); L=$HOME/.cache/404hz-launcher/release; D=${D:-:87}; P=${P:-8932}
Xvfb $D -screen 0 1500x940x24 >/dev/null 2>&1 & X=$!
python3 -I - "$T/web" $P <<'PY' & W=$!
import sys,http.server,time,os
os.makedirs(sys.argv[1],exist_ok=True); os.chdir(sys.argv[1])
class H(http.server.SimpleHTTPRequestHandler):
    def log_message(s,*a): pass
    def copyfile(s,a,b):
        while (k:=a.read(1<<18)): b.write(k); time.sleep(.02)
http.server.ThreadingHTTPServer(('127.0.0.1',int(sys.argv[2])),H).serve_forever()
PY
trap 'pkill -f "^$T/" 2>/dev/null; kill $W $X 2>/dev/null; rm -rf "$T"' EXIT
export DISPLAY=$D LIBGL_ALWAYS_SOFTWARE=1 HZ404_UPDATES=http://127.0.0.1:$P HZ404_LAUNCHER_DATA=$T/inst XDG_DATA_HOME=$T/share HZ404_DATA=$T/datos HZ404_SHOT=$T/s.ppm PIPEWIRE_NODE=ninguno; unset WAYLAND_DISPLAY; sleep 1
cp "$L/hz404-launcher" "$T/Launcher"
sirve(){ rm -rf "$T/web/"*; mkdir -p "$T/v"; rm -rf "$T/v/"*; printf '%b' "$2" > "$T/v/404Hz-linux-x86_64"; [ "$3" = real ] && cp "$HOME/.cache/404hz-publicar/release/hz404" "$T/v/404Hz-linux-x86_64"; [ -n "$4" ] && cp "$L/hz404-launcher" "$T/v/404Hz-Launcher-linux-x86_64"; XDG_CONFIG_HOME=$HOME/.config "$L/publicar" firmar "$T/v" "$1" "${4:-1.0.0}" "Nota de la $1" >/dev/null; cp "$T/v/"* "$T/web/"; }
abre(){ "$T/Launcher" --abrir 404hz > "$T/log" 2>&1 & A=$!; }
fin(){ for i in $(seq ${1:-60}); do kill -0 $A 2>/dev/null || return 0; sleep .2; done; return 1; }
ver(){ python3 -I -c "import json;print(json.load(open('$T/inst/instalada.json'))['version'])" 2>/dev/null; }
ok(){ if eval "$2"; then echo "ok    $1"; else echo "FALLA $1 (versión $(ver)) $(tail -2 "$T/log")"; fi; }
foto(){ [ -n "$FOTOS" ] && ffmpeg -v error -y -f x11grab -video_size 1500x940 -i $D -frames:v 1 -vf crop=560:390:470:275 "$FOTOS/$1.png"; }

export HZ404_CHECK_SECS=3; mkdir -p "$T/cfg" "$T/musica"; echo "XDG_MUSIC_DIR=\"$T/musica\"" > "$T/cfg/user-dirs.dirs"; export XDG_CONFIG_HOME=$T/cfg; cp "$R"/native/pruebas/st.mp3 "$T/musica/"
app(){ pgrep -f "^$T/inst/404Hz-$1" | head -1; }
j(){ python3 -I -c "import json;s=json.load(open('$T/s.json'));print($1)" 2>/dev/null; }
frente(){ for i in $(seq 20); do w=$(xdotool search --name "$1" 2>/dev/null | tail -1); [ -n "$w" ] && break; sleep .2; done; xdotool windowraise $w windowfocus $w; }
sirve 1.0.0 '' real; abre; ok "instala y abre la app real" 'fin && [ -n "$(app 1.0.0)" ]'; sleep 2
abre; ok "abrirlo otra vez no duplica la app" 'fin 30 && [ $(pgrep -fc "^$T/inst/404Hz") = 1 ]'
sirve 1.0.1 '' real; abre; sleep 2.5; frente '^HelloScript Launcher$'; sleep .5; ok "app abierta: pregunta y no toca nada" 'kill -0 $A && [ -n "$(app 1.0.0)" ] && [ "$(ver)" = 1.0.0 ]'; foto a_pregunta; xdotool mousemove 655 560 click 1; ok "«Ahora no» la deja como estaba" 'fin 15 && [ -n "$(app 1.0.0)" ] && [ "$(ver)" = 1.0.0 ]'
abre; sleep 2.5; frente '^HelloScript Launcher$'; sleep .5; xdotool mousemove 846 560 click 1; ok "«Actualizar» cierra, actualiza y vuelve a abrir (con la app tapada)" 'fin 100 && [ -z "$(app 1.0.0)" ] && [ -n "$(app 1.0.1)" ] && [ "$(ver)" = 1.0.1 ] && [ -f $T/datos/biblioteca.json ]'
sirve 1.0.2 '' real; echo malo >> "$T/web/404Hz-linux-x86_64"; w=$(xdotool search --name '^404 Hz$' | tail -1); xdotool windowmove $w 0 0 windowsize $w 1500 940 windowfocus $w; sleep 6; xdotool mousemove 305 25; sleep .3; FULL(){ [ -n "$FOTOS" ] && ffmpeg -v error -y -f x11grab -video_size 1500x940 -i $D -frames:v 1 "$FOTOS/$1.png"; }; FULL b_boton; xdotool click 1; sleep .6; FULL b_dialogo
xdotool mousemove 864 549 click 1; sleep 4; ok "descarga dañada: la app no se cierra" '[ -n "$(app 1.0.1)" ] && [ "$(ver)" = 1.0.1 ]'; pkill -f "^$T/Launcher"; sleep 18
sirve 1.0.2 '' real; xdotool windowraise $w windowfocus $w; sleep .3; xdotool mousemove 305 25 click 1; sleep .6; xdotool mousemove 864 549 click 1; for i in $(seq 40); do sleep .3; [ -n "$(app 1.0.2)" ] && break; done; ok "actualizar desde la propia app" '[ -z "$(app 1.0.1)" ] && [ -n "$(app 1.0.2)" ] && [ "$(ver)" = 1.0.2 ]'
sleep 3; pkill -f "^$T/inst/404Hz-1.0.2"; sleep .5; abre; ok "si la app se cayó, no se queda creyendo que sigue abierta" 'fin && [ -n "$(app 1.0.2)" ]'
