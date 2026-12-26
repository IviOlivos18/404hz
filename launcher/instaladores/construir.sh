#!/bin/bash
# Se ejecuta dentro del contenedor: /src es el código (solo lectura), /out la salida, /cache la compilación.
set -euo pipefail
v=$1; export CARGO_HOME=/cache/cargo; mkdir -p $CARGO_HOME /cache/obra; cd /cache/obra
rm -rf native core launcher build; for d in native core launcher build; do mkdir -p $d; done
tar -C /src -cf - --exclude=target --exclude=native/android --exclude=native/pruebas --exclude=core/bin native core launcher build/icon.png | tar xf -
for t in x86_64-unknown-linux-gnu x86_64-pc-windows-gnu; do
  [ $t = x86_64-pc-windows-gnu ] && { x86_64-w64-mingw32-windres launcher/instaladores/icono.rc -O coff -o /cache/icono.o -I launcher/instaladores; export RUSTFLAGS="-C link-arg=/cache/icono.o -C link-arg=-static"; } || export RUSTFLAGS=
  CARGO_TARGET_DIR=/cache/target cargo build --release --target $t --bin hz404 --manifest-path native/Cargo.toml
  CARGO_TARGET_DIR=/cache/target cargo build --release --target $t --bin hz404-launcher --manifest-path launcher/Cargo.toml
done
L=/cache/target/x86_64-unknown-linux-gnu/release; W=/cache/target/x86_64-pc-windows-gnu/release
install -m755 $L/hz404 /out/404Hz-linux-x86_64; install -m755 $L/hz404-launcher /out/404Hz-Launcher-linux-x86_64
install -m755 $W/hz404.exe /out/404Hz-windows-x86_64.exe; install -m755 $W/hz404-launcher.exe /out/404Hz-Launcher-windows-x86_64.exe
# El instalador de Windows se crea aparte (todo.sh): el NSIS de Ubuntu 22.04 genera archivos que se cierran al abrirlos.
D=/cache/deb; rm -rf $D; mkdir -p $D/DEBIAN $D/usr/bin $D/usr/share/applications $D/usr/share/pixmaps; install -m755 $L/hz404-launcher $D/usr/bin/404hz; install -m644 build/icon.png $D/usr/share/pixmaps/404hz.png
printf '[Desktop Entry]\nType=Application\nName=404 Hz\nComment=Tu cabina de DJ\nExec=/usr/bin/404hz --abrir 404hz\nIcon=404hz\nCategories=AudioVideo;Audio;\nTerminal=false\n' > $D/usr/share/applications/404hz.desktop
printf 'Package: 404hz\nVersion: %s\nArchitecture: amd64\nMaintainer: Ivi Olivos <IviOlivos18@users.noreply.github.com>\nSection: sound\nPriority: optional\nDepends: libc6 (>= 2.35), libasound2t64 | libasound2 (>= 1.2), libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0\nRecommends: ffmpeg, yt-dlp, xdg-desktop-portal\nHomepage: https://github.com/IviOlivos18\nDescription: 404 Hz, tu cabina de DJ\n Instala el launcher, que descarga 404 Hz y la mantiene al dia.\n' $v > $D/DEBIAN/control
dpkg-deb --root-owner-group --build $D /out/404Hz-Instalador-Linux.deb >/dev/null
chmod 644 /out/*.deb; ls -la /out
