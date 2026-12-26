#!/bin/bash
# Crea los programas y los instaladores de Linux y Windows con podman:  ./todo.sh 1.0.0   (salen en dist/instaladores)
set -euo pipefail
v=$1; aqui=$(cd "$(dirname "$0")" && pwd); raiz=$(cd "$aqui/../.." && pwd); c=$HOME/.cache/404hz-contenedor; out=$raiz/dist/instaladores; mkdir -p "$c/cache" "$out"
podman image exists 404hz-constructor || podman build -t 404hz-constructor -f "$aqui/Containerfile" "$aqui"
podman image exists 404hz-nsis || podman build -t 404hz-nsis -f "$aqui/Containerfile.nsis" "$aqui"
podman run --rm -v "$raiz":/src:ro -v "$c/cache":/cache -v "$out":/out localhost/404hz-constructor bash /src/launcher/instaladores/construir.sh "$v"
podman run --rm -v "$aqui":/i:ro -v "$out":/out localhost/404hz-nsis makensis -V2 -DVERSION="$v" -DSALIDA=/out/404Hz-Instalador-Windows.exe -DICONO=/i/404hz.ico -DLANZADOR=/out/404Hz-Launcher-windows-x86_64.exe /i/windows.nsi
ls -la "$out"
