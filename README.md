# 404 Hz

Tu cabina de DJ para Windows, macOS y Linux. Creada por Ivi Olivos.

**[Descargar la última versión](https://github.com/IviOlivos18/404hz/releases/latest)**

| Sistema | Archivo |
|---|---|
| Windows 10 o más nuevo (64 bits) | `404Hz-Instalador-Windows.exe` |
| macOS 11 o más nuevo | `404Hz-Instalador-Mac.dmg` (si aparece en la versión) |
| Ubuntu 22.04, Debian 12 o más nuevos | `404Hz-Instalador-Linux.deb` |
| Otros Linux | `404Hz-Launcher-linux-x86_64` (dale permiso de ejecución) |

El instalador pone el launcher, que descarga 404 Hz y la mantiene al día. Los demás archivos los usa el launcher.

Los instaladores no llevan certificado de pago, así que Windows y macOS muestran un aviso la primera vez. Para usar YouTube (solo vídeos con licencia Creative Commons) hacen falta `yt-dlp` y `ffmpeg`.

## Compilar

    cargo run --release --manifest-path native/Cargo.toml

- `native/`: la app
- `core/`: motor que abre y analiza las pistas
- `launcher/`: launcher, actualizaciones firmadas e instaladores
