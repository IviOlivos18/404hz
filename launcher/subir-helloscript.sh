#!/bin/bash
# Publica helloscript, en su propia sección de Releases:  ./subir-helloscript.sh "Qué cambió" ...
set -euo pipefail
aqui=$(cd "$(dirname "$0")" && pwd); repo=git@github.com:IviOlivos18/404hz.git; v=$(sed -n 's/^version = "\(.*\)"/\1/p' "$aqui/Cargo.toml" | head -1); d=$aqui/../dist/helloscript/v$v
for f in helloscript-Instalador-{Windows.exe,Linux.deb,Mac.dmg} helloscript-linux-x86_64; do [ -f "$d/$f" ] || { echo "Falta $d/$f"; exit 1; }; done
t=$(mktemp -d -p "$HOME/.cache"); trap 'rm -rf "$t"' EXIT; mkdir -p "$t/archivos" "$t/.github/workflows"; cp "$d"/helloscript-Instalador-* "$d/helloscript-linux-x86_64" "$t/archivos/"; cp "$aqui/instaladores/publicar-helloscript.yml" "$t/.github/workflows/publicar.yml"
echo "$v" > "$t/version.txt"; printf -- '- %s\n' "$@" > "$t/notas.md"; cd "$t"; git init -q -b publicar-helloscript; git add .; git -c user.name=IviOlivos18 -c user.email=IviOlivos18@users.noreply.github.com commit -qm "Publicar helloscript $v"
git push -q "$repo" :refs/heads/publicar-helloscript 2>/dev/null || true; git push -q "$repo" publicar-helloscript; echo "Enviado helloscript $v"
