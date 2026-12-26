#!/bin/bash
# Prepara una versión de 404 Hz y, con --subir, la publica para que todos se actualicen.
#   ./publicar.sh 1.0.1 "Qué cambió" "Otra cosa"      la deja lista en dist/publicar/
#   ./publicar.sh --subir 1.0.1 "Qué cambió"          además la publica en GitHub
# Incluye los instaladores de Linux y Windows; los de Mac se dejan antes en dist/mac/vVERSIÓN/.
set -euo pipefail
cd "$(dirname "$0")/.."; repo=IviOlivos18/404hz; subir=; [ "${1:-}" = --subir ] && { subir=1; shift; }
v=${1:-}; shift || true; [[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Falta la versión, por ejemplo 1.0.1"; exit 1; }
if [ -n "$subir" ]; then command -v gh >/dev/null && gh auth status >/dev/null 2>&1 || { echo "Primero instala gh y entra con: gh auth login"; exit 1; }; gh repo view "$repo" >/dev/null 2>&1 || { echo "No existe el repositorio $repo"; exit 1; }; fi
sed -i "0,/^version = .*/s//version = \"$v\"/" native/Cargo.toml
lv=$(sed -n 's/^version = "\(.*\)"/\1/p' launcher/Cargo.toml | head -1); cache=$HOME/.cache
# Linux y Windows se compilan en un contenedor (sirven en Ubuntu 22.04 o más nuevo) junto con sus instaladores.
CARGO_TARGET_DIR=$cache/404hz-launcher cargo build --release --bin publicar --manifest-path launcher/Cargo.toml
./launcher/instaladores/todo.sh "$v"
d=dist/publicar/v$v; [ -e "$d" ] && mv "$d" "$d.anterior-$(date +%s)"; mkdir -p "$d"
cp dist/instaladores/404Hz-* "$d/"
# Los de Mac salen de GitHub Actions («Mac nativa»). Solo se usan si son de esta misma versión.
if [ -d "dist/mac/v$v" ]; then cp "dist/mac/v$v"/404Hz-* "$d/"; else echo "Aviso: esta versión va sin Mac (falta dist/mac/v$v)"; fi
"$cache/404hz-launcher/release/publicar" firmar "$d" "$v" "$lv" "$@"
[ -z "$subir" ] && { echo "Lista en $d. Para publicarla, repite con --subir"; exit 0; }
printf -- '- %s\n' "$@" | gh release create "v$v" "$d"/* --repo "$repo" --title "404 Hz $v" --notes-file - --latest
echo "Publicada. Quien abra el launcher se actualizará solo."
