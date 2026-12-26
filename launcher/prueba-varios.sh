#!/bin/bash
# Prueba la lista con varios proyectos: instalar, abrir, actualizar, firmas y sin internet.
T=$(mktemp -d); R=$(cd "$(dirname "$0")/.." && pwd); L=$HOME/.cache/404hz-launcher/release; D=${D:-:86}; P=${P:-8933}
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
pub(){ XDG_CONFIG_HOME=$HOME/.config "$L/publicar" "$@" >/dev/null; }
lista(){ printf '%s' "$1" > "$T/p.json"; pub catalogo "$T/p.json" "$T/web/catalogo.json"; }
P1='{"id":"404hz","name":"404 Hz","about":"Tu cabina de DJ","repo":"https://github.com/IviOlivos18/404hz","color":"ff9576"}'; P2='{"id":"otra-app","name":"Otra App","about":"Proyecto de prueba","repo":"https://github.com/IviOlivos18/otra-app","color":"8fb8f0"}'
otra(){ rm -rf "$T/o"; mkdir -p "$T/o" "$T/web/otra-app"; printf '#!/bin/sh\necho "$LAUNCHER_APP $LAUNCHER_DIR" > %s/otra.txt\nsleep 5\n' "$T" > "$T/o/otra-app-linux-x86_64"; pub proyecto otra-app "$T/o" "$1" "Nota"; cp "$T/o/"* "$T/web/otra-app/"; }
abre(){ "$T/Launcher" "$@" > "$T/log" 2>&1 & A=$!; }
fin(){ for i in $(seq ${1:-60}); do kill -0 $A 2>/dev/null || return 0; sleep .2; done; return 1; }
ver(){ python3 -I -c "import json;print(json.load(open('$T/inst/$1instalada.json'))['version'])" 2>/dev/null; }
ok(){ if eval "$2"; then echo "ok    $1"; else echo "FALLA $1 $(tail -2 "$T/log")"; fi; }
foto(){ [ -n "$FOTOS" ] && ffmpeg -v error -y -f x11grab -video_size 1500x940 -i $D -frames:v 1 -vf crop=520:340:490:300 "$FOTOS/$1.png"; }
clic(){ xdotool mousemove $1 $2; sleep .2; xdotool click 1; }
O=apps/otra-app/
mkdir -p "$T/v"; printf '#!/bin/sh\nsleep 5\n' > "$T/v/404Hz-linux-x86_64"; cp "$L/hz404-launcher" "$T/v/404Hz-Launcher-linux-x86_64"; pub firmar "$T/v" 1.0.0 9.0.0 "Nota"; cp "$T/v/"* "$T/web/"
abre; sleep 2.5; foto v_una; ok "sin lista publicada enseña 404 Hz y espera" 'kill -0 $A && [ ! -f $T/inst/instalada.json ]'; kill $A; wait $A 2>/dev/null
lista "[$P1,$P2]"; otra 1.0.0; abre; sleep 2.5; foto v_dos; antes=$(stat -c %i "$T/Launcher"); clic 926 475; ok "instala y abre el segundo proyecto" 'fin && [ "$(ver $O)" = 1.0.0 ] && [ ! -f $T/inst/instalada.json ]'
ok "el proyecto sabe quién lo abrió y dónde está" '[ "$(cat $T/otra.txt)" = "otra-app $T/inst/apps/otra-app" ]'; ok "el launcher se renueva aunque se abra otro proyecto" '[ $antes != $(stat -c %i $T/Launcher) ]'
otra 1.1.0; abre; sleep 2.5; foto v_nueva; clic 926 475; ok "actualiza desde la lista" 'fin && [ "$(ver $O)" = 1.1.0 ]'
abre --abrir otra-app; ok "acceso directo a un proyecto" 'fin && [ "$(ver $O)" = 1.1.0 ]'
abre; sleep 2.5; clic 926 397; ok "404 Hz sigue en su carpeta de siempre" 'fin && [ "$(ver)" = 1.0.0 ] && [ -f $T/inst/404Hz-1.0.0 ]'
rm "$T/web/otra-app/"*; sed 's/404Hz-linux/otra-app-linux/' "$T/web/version.json" >/dev/null; cp "$T/web/version.json" "$T/web/version.json.sig" "$T/web/404Hz-linux-x86_64" "$T/web/otra-app/"; rm -rf "$T/inst/apps"; abre --abrir otra-app; sleep 3; foto v_ajena; ok "una versión firmada para otro proyecto no se instala" 'kill -0 $A && [ ! -f $T/inst/${O}instalada.json ]'; kill $A; wait $A 2>/dev/null
cp "$T/web/catalogo.json" "$T/buena.json"; sed -i 's/Otra App/Otra Mala/' "$T/web/catalogo.json"; abre; sleep 2.5; ok "una lista cambiada se rechaza" 'cmp -s $T/buena.json $T/inst/catalogo.json'; kill $A; wait $A 2>/dev/null
kill $W; wait $W 2>/dev/null; abre; sleep 2.5; foto v_sinred; clic 926 397; ok "sin internet enseña la lista y abre lo instalado" 'fin && [ "$(ver)" = 1.0.0 ]'
cp "$L/hz404-launcher" "$T/404Hz-Launcher"; "$T/404Hz-Launcher" > "$T/log" 2>&1 & A=$!; ok "el launcher de «Solo 404 Hz» abre 404 Hz sin enseñar la lista" 'fin 40'
