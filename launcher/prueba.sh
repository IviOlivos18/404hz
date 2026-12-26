#!/bin/bash
# Prueba el launcher de punta a punta con un servidor local y una pantalla virtual.
T=$(mktemp -d); R=$(cd "$(dirname "$0")/.." && pwd); L=$HOME/.cache/404hz-launcher/release; D=${D:-:88}; P=${P:-8931}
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
cp "$L/hz404-launcher" "$T/404Hz-Launcher"
sirve(){ rm -rf "$T/web/"*; mkdir -p "$T/v"; rm -rf "$T/v/"*; printf '%b' "$2" > "$T/v/404Hz-linux-x86_64"; [ "$3" = real ] && cp "$HOME/.cache/404hz-publicar/release/hz404" "$T/v/404Hz-linux-x86_64"; [ -n "$4" ] && cp "$L/hz404-launcher" "$T/v/404Hz-Launcher-linux-x86_64"; XDG_CONFIG_HOME=$HOME/.config "$L/publicar" firmar "$T/v" "$1" "${4:-1.0.0}" "Nota de la $1" >/dev/null; cp "$T/v/"* "$T/web/"; }
abre(){ "$T/404Hz-Launcher" --abrir 404hz > "$T/log" 2>&1 & A=$!; }
fin(){ for i in $(seq ${1:-60}); do kill -0 $A 2>/dev/null || return 0; sleep .2; done; return 1; }
ver(){ python3 -I -c "import json;print(json.load(open('$T/inst/instalada.json'))['version'])" 2>/dev/null; }
ok(){ if eval "$2"; then echo "ok    $1"; else echo "FALLA $1 (versión $(ver)) $(tail -2 "$T/log")"; fi; }
foto(){ [ -n "$FOTOS" ] && ffmpeg -v error -y -f x11grab -video_size 1500x940 -i $D -frames:v 1 -vf crop=560:390:470:275 "$FOTOS/$1.png"; }
espera='#!/bin/sh\nsleep 6\n'
abre; sleep 2; ok "sin versión publicada lo dice y no se cierra" 'kill -0 $A'; foto l_nada; kill $A; wait $A 2>/dev/null
sirve 1.0.0 '' real; abre; sleep .9; foto l_baja; ok "instala y abre 404 Hz de verdad" 'fin && [ "$(ver)" = 1.0.0 ] && pgrep -f "^$T/inst/404Hz-1.0.0" >/dev/null'; pkill -f "^$T/inst/"
sirve 1.0.1 "$espera"; abre; ok "se actualiza solo a la 1.0.1" 'fin && [ "$(ver)" = 1.0.1 ] && [ -f $T/inst/404Hz-1.0.0 ]'
abre; ok "sin novedades solo abre" 'fin && [ "$(ver)" = 1.0.1 ]'
sirve 1.0.2 "$espera"; echo malo >> "$T/web/404Hz-linux-x86_64"; abre; ok "archivo cambiado: no lo instala y abre la que hay" 'fin && [ "$(ver)" = 1.0.1 ] && ! ls $T/inst/*.parte $T/inst/404Hz-1.0.2 2>/dev/null | grep -q .'
sirve 1.0.2 "$espera"; sed -i 's/Nota/Otra/' "$T/web/version.json"; abre; ok "firma falsa: la rechaza" 'fin && [ "$(ver)" = 1.0.1 ]'
sirve 0.9.0 "$espera"; abre; ok "nunca baja a una más vieja" 'fin && [ "$(ver)" = 1.0.1 ]'
sirve 1.0.3 '#!/bin/sh\nexit 3\n'; abre; sleep 3; ok "si la nueva falla, avisa" 'kill -0 $A && [ "$(ver)" = 1.0.3 ]'; foto l_falla; xdotool mousemove 856 519 click 1; ok "volver a la anterior" 'fin && [ "$(ver)" = 1.0.1 ]'
abre; ok "no insiste con la que falló" 'fin && [ "$(ver)" = 1.0.1 ]'
sirve 1.0.4 "$espera" '' 9.0.0; echo '#' >/dev/null; antes=$(stat -c %i "$T/404Hz-Launcher"); abre; ok "el launcher también se renueva" 'fin && [ "$(ver)" = 1.0.4 ] && [ $antes != $(stat -c %i $T/404Hz-Launcher) ] && cmp -s $T/404Hz-Launcher $L/hz404-launcher'
kill $W; wait $W 2>/dev/null; abre; ok "sin internet abre la instalada" 'fin && [ "$(ver)" = 1.0.4 ]'
