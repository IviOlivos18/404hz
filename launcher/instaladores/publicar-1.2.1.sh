#!/bin/bash
set -euo pipefail
R=git@github.com:IviOlivos18/404hz.git; H=72d13618317c26264ba808d812df5b53c9473787; v=1.2.1; cd ~/404hz; d=dist/publicar/v$v
apk=native/android/app/build/outputs/apk/release/app-release.apk; T=~/.local/share/404hz-android; export JAVA_HOME=$T/jdk-17; B=$(ls -d $T/sdk/build-tools/* | tail -1)
$B/aapt dump badging $apk | grep "versionCode='10004' versionName='1.2.1-mobile'" >/dev/null || { echo "APK de otra versión"; exit 1; }
$B/apksigner verify --print-certs $apk | grep 5a13c96dc5ae0c5a18da421e9a545382fb954b187b03b5c31ba9b66cc4905065 >/dev/null || { echo "APK con otra firma"; exit 1; }
[ ! -e $d ] || { echo "ya existe $d"; exit 1; }
t=$(mktemp -d -p ~/.cache); git clone -q --depth 1 -b mac-lista $R $t/m; git -C $t/m log --format=%s | grep -q $H || { echo "Mac de otra versión"; exit 1; }
mkdir -p dist/mac/v$v $d; cp $t/m/404Hz-* dist/mac/v$v/; rm -rf "$t"
cp dist/instaladores/404Hz-* dist/mac/v$v/404Hz-* $d/
N=("Busca canciones en YouTube y carga cualquiera de los resultados, también desde el teléfono" "El buscador separa Originales y Libres" "En Android, la búsqueda muestra canciones en lugar de videos musicales")
~/.cache/404hz-launcher/release/publicar firmar $d $v 1.2.2 "${N[@]}"
./launcher/subir.sh $d $v "${N[@]}"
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
cd $t; git init -q -b publicar-android; git add .; git -c user.name=IviOlivos18 -c user.email=IviOlivos18@users.noreply.github.com commit -qm "404 Hz para Android $v"; git push -q $R publicar-android; cd ~; rm -rf "$t"; echo enviado
