#!/bin/bash
# Publica una versión ya firmada en Releases usando solo la llave SSH:  ./subir.sh CARPETA VERSION "Qué cambió" ...
# Empuja la rama «publicar» con los archivos; GitHub Actions crea la versión con ellos.
set -euo pipefail
d=$(cd "$1" && pwd); v=$2; shift 2; aqui=$(cd "$(dirname "$0")" && pwd); repo=git@github.com:IviOlivos18/404hz.git
[ -f "$d/version.json.sig" ] || { echo "Falta firmar $d"; exit 1; }
grep -q "\"$v\"" "$d/version.json" || { echo "La carpeta no es de la versión $v"; exit 1; }
t=$(mktemp -d -p "$HOME/.cache"); trap 'rm -rf "$t"' EXIT; mkdir -p "$t/archivos" "$t/.github/workflows"
cp "$d"/404Hz-* "$d/version.json" "$d/version.json.sig" "$t/archivos/"; cp "$aqui/instaladores/publicar.yml" "$t/.github/workflows/"
echo "$v" > "$t/version.txt"; printf -- '- %s\n' "$@" > "$t/notas.md"; cd "$t"; git init -q -b publicar; git add .
git -c user.name=IviOlivos18 -c user.email=IviOlivos18@users.noreply.github.com commit -qm "Publicar $v"
# La rama es de usar y tirar: se quita la anterior y se sube la nueva.
git push -q "$repo" :refs/heads/publicar 2>/dev/null || true
git push -q "$repo" publicar; echo "Enviada la $v. Aparece en unos segundos en https://github.com/IviOlivos18/404hz/releases"
