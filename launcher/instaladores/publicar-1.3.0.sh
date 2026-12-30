#!/bin/bash
# Publica la 1.3.0. Uso: publicar-1.3.0.sh COMMIT (el que se subió a «construir-mac»), o «sin-mac» para sacar Linux, Windows y Android antes.
# Si ya salió sin Mac, repetir con COMMIT añade solo los de Mac.
set -euo pipefail
R=git@github.com:IviOlivos18/404hz.git; H=$1; v=1.3.0; cd "$(dirname "$0")/../.."; d=dist/publicar/v$v
apk=native/android/app/build/outputs/apk/release/app-release.apk; T=~/.local/share/404hz-android; export JAVA_HOME=$T/jdk-17; B=$(ls -d $T/sdk/build-tools/* | tail -1)
$B/aapt dump badging $apk | grep "versionCode='10005' versionName='1.3.0-mobile'" >/dev/null || { echo "APK de otra versión"; exit 1; }
$B/apksigner verify --print-certs $apk | grep 5a13c96dc5ae0c5a18da421e9a545382fb954b187b03b5c31ba9b66cc4905065 >/dev/null || { echo "APK con otra firma"; exit 1; }
otra=; [ -d $d ] && ! ls $d/*macos* >/dev/null 2>&1 && [ $H != sin-mac ] && otra=1
[ -n "$otra" ] || [ ! -e $d ] || { echo "ya existe $d"; exit 1; }
mkdir -p $d
if [ $H != sin-mac ]; then t=$(mktemp -d -p ~/.cache); git clone -q --depth 1 -b mac-lista $R $t/m; git -C $t/m log --format=%s | grep -q $H || { echo "Mac de otra versión"; exit 1; }; mkdir -p dist/mac/v$v $d; cp $t/m/404Hz-* dist/mac/v$v/; rm -rf "$t"; cp dist/mac/v$v/404Hz-* $d/; fi
[ -n "$otra" ] || cp dist/instaladores/404Hz-* $d/
N=("El teléfono controla la computadora aunque sea él quien da la zona wifi, casi sin retraso, y la encuentra solo" "La app del teléfono abre directo en los platos" "Línea del punto Cue en las ondas, también en el teléfono" "Controladores: sin saltos al tomar un fader, y loops, saltos, efectos y pads asignables" "Escribe el número de pulsos del loop, y más colores para tus carpetas" "Las carpetas de un disco externo solo salen cuando está conectado" "Comandos para las teclas: escríbelos, pruébalos y dales una tecla en Configuración → Teclado" "Al reproducir, la canción suena tal cual, sin moverse para cuadrar. Automix sí las cuadra" "Canciones y vídeos de cualquier duración, sin cargar el equipo" "Arrastra archivos desde tus carpetas a Lista, Karaoke o Automix" "En Linux, los discos externos aparecen solos")
~/.cache/404hz-launcher/release/publicar firmar $d $v 1.2.2 "${N[@]}"
./launcher/subir.sh $d $v "${N[@]}"
[ -z "$otra" ] || { echo "Mac añadida"; exit; }
t=$(mktemp -d -p ~/.cache); mkdir -p $t/.github/workflows; cp $apk $t/404Hz-Android-$v.apk; cp $apk dist/404Hz-Android-$v.apk
cat > $t/.github/workflows/p.yml <<'Y'
name: Publicar Android
on: { push: { branches: [publicar-android] } }
permissions: { contents: write }
jobs:
  p:
    runs-on: ubuntu-latest
    env: { GH_TOKEN: '${{ github.token }}' }
    steps:
      - uses: actions/checkout@v4
      - run: gh release upload android 404Hz-Android-*.apk
Y
cd $t; git init -q -b publicar-android; git add .; git -c user.name=IviOlivos18 -c user.email=IviOlivos18@users.noreply.github.com commit -qm "404 Hz para Android $v"
git push -q $R :refs/heads/publicar-android 2>/dev/null || true; git push -q $R publicar-android; cd ~; rm -rf "$t"; echo enviado
