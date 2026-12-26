# 404 Hz

Tu cabina de DJ para Windows, macOS y Linux. Creada por Ivi Olivos.

Elige una de las dos descargas:

## Solo 404 Hz

**[Descargar 404 Hz](https://github.com/IviOlivos18/404hz/releases/latest)**. Instala 404 Hz y la mantiene al día.

| Sistema | Archivo |
|---|---|
| Windows 10 o más nuevo (64 bits) | `404Hz-Instalador-Windows.exe` |
| macOS 11 o más nuevo | `404Hz-Instalador-Mac.dmg` |
| Ubuntu 22.04, Debian 12 o más nuevos | `404Hz-Instalador-Linux.deb` |
| Otros Linux | `404Hz-Launcher-linux-x86_64` (dale permiso de ejecución) |

## helloscript

**[Descargar helloscript](https://github.com/IviOlivos18/404hz/releases/tag/helloscript-v1.2.0)**. Es una app aparte que reúne todos los proyectos de Ivi Olivos: los instala, los actualiza y los abre. Hoy está 404 Hz; los próximos aparecerán ahí solos.

| Sistema | Archivo |
|---|---|
| Windows 10 o más nuevo (64 bits) | `helloscript-Instalador-Windows.exe` |
| macOS 11 o más nuevo | `helloscript-Instalador-Mac.dmg` |
| Ubuntu 22.04, Debian 12 o más nuevos | `helloscript-Instalador-Linux.deb` |
| Otros Linux | `helloscript-linux-x86_64` (dale permiso de ejecución) |

## Antes de instalar

Los instaladores no llevan certificado de pago, así que Windows y macOS muestran un aviso la primera vez. Para usar YouTube (solo vídeos con licencia Creative Commons) hacen falta `yt-dlp` y `ffmpeg`.

## Compilar

    cargo run --release --manifest-path native/Cargo.toml

- `native/`: la app
- `core/`: motor que abre y analiza las pistas
- `launcher/`: helloscript, actualizaciones firmadas e instaladores. [Cómo añadir un proyecto](launcher/PROYECTOS.md)
