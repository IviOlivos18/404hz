#!/bin/bash
# Publica la 1.4.2 con la sesión de «gh», sin depender de GitHub Actions. Antes: todo.sh 1.4.2, el APK, y el código en main.
# publicar-1.4.2.sh: Linux, Windows y Android.  publicar-1.4.2.sh mac COMMIT: añade Mac cuando «construir-mac» haya terminado.
set -euo pipefail
R=IviOlivos18/404hz; v=1.4.2; cd "$(dirname "$0")/../.."; d=dist/publicar/v$v; F=~/.cache/404hz-launcher/release/publicar
N=("Botón →0%: regresa el tempo poco a poco a la velocidad original, y ves cuánto le agregaste" "Teléfono: tempo con su botón, y el loop activo se ve en la onda y en cada plato" "Botón de vídeo siempre a la vista, y su ventana sale flotando" "Los visuales siguen lo que se oye, una canción o las dos, sin transición" "Sandbox con icono nuevo y su mesita: lo que oye el público y donde vas ensayando" "El teléfono ya no cambia entre uno y dos platos: eso se elige en la computadora")
if [ "${1:-}" = mac ]; then
  t=$(mktemp -d -p ~/.cache); git clone -q --depth 1 -b mac-lista git@github.com:$R.git $t/m; git -C $t/m log --format=%s | grep -q "$2" || { echo "Mac de otra versión"; exit 1; }
  mkdir -p dist/mac/v$v; cp $t/m/404Hz-* dist/mac/v$v/; rm -rf "$t"; cp dist/mac/v$v/404Hz-* $d/; $F firmar $d $v 1.2.2 "${N[@]}"
  gh release upload v$v -R $R --clobber dist/mac/v$v/404Hz-*; gh release upload v$v -R $R --clobber $d/version.json $d/version.json.sig; echo "Mac añadida"; exit
fi
apk=native/android/app/build/outputs/apk/release/app-release.apk; T=~/.local/share/404hz-android; export JAVA_HOME=$T/jdk-17; B=$(ls -d $T/sdk/build-tools/* | tail -1)
$B/aapt dump badging $apk | grep "versionCode='10010' versionName='1.4.2-mobile'" >/dev/null || { echo "APK de otra versión"; exit 1; }
$B/apksigner verify --print-certs $apk | grep 5a13c96dc5ae0c5a18da421e9a545382fb954b187b03b5c31ba9b66cc4905065 >/dev/null || { echo "APK con otra firma"; exit 1; }
[ "$(git rev-parse HEAD)" = "$(git ls-remote origin refs/heads/main | cut -f1)" ] || { echo "main no está subida"; exit 1; }
[ ! -e $d ] || { echo "ya existe $d"; exit 1; }; mkdir -p $d; cp dist/instaladores/404Hz-* $d/; cp $apk dist/404Hz-Android-$v.apk
$F firmar $d $v 1.2.2 "${N[@]}"
# Se llena como borrador y se hace pública al final: nadie ve una versión a medias.
printf -- '- %s\n' "${N[@]}" | gh release create v$v -R $R --draft --target "$(git rev-parse HEAD)" --title "404 Hz $v" --notes-file - $d/404Hz-* $d/version.json $d/version.json.sig
gh release edit v$v -R $R --draft=false --latest; gh release upload android -R $R dist/404Hz-Android-$v.apk; echo publicada
