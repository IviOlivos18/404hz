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

## HelloScript Launcher

Para tener 404 Hz y el resto de los proyectos de Ivi Olivos en una sola app, en computadora o en teléfono: **[descargar HelloScript Launcher](https://github.com/IviOlivos18/helloscript-launcher/releases/latest)**. Tiene su [propio repositorio](https://github.com/IviOlivos18/helloscript-launcher).

## Android

[Descargar HelloScript Launcher](https://github.com/IviOlivos18/helloscript-launcher/releases/latest) para Android (el archivo `.apk`). Ábrelo, toca **Instalar** en 404 Hz y confirma la instalación en Android. También puedes descargar la [APK de 404 Hz](https://github.com/IviOlivos18/404hz/releases/tag/android) directamente.

La app es el mando de 404 Hz en tu computadora. Al abrirla ves la **Cabina**: mueves los dos discos, los volúmenes y el crossfader, y todo ocurre en la computadora. También cargas canciones de tu biblioteca o de YouTube.

La primera vez, activa **Configuración → Teléfono** en la computadora y toca **Escanear código** en Android. Los dos equipos deben usar el mismo wifi. Después se conecta sola. Si no conecta, pulsa **Permitir teléfono** en la computadora. Con **Mezclar solo en este teléfono** la usas sin computadora.

Las canciones se eligen en una ventana, de tus carpetas o de YouTube. Tu música viaja por el wifi de casa; buscar en YouTube necesita internet.

La APK usa [NewPipe Extractor](https://github.com/TeamNewPipe/NewPipeExtractor), con licencia GPL-3.0, y se distribuye bajo esa licencia.

## Antes de instalar

Los instaladores no llevan certificado de pago, así que Windows y macOS muestran un aviso la primera vez. Para cargar canciones de YouTube hace falta `yt-dlp`. El vídeo y algunos formatos (WMV, WMA, WEBM) usan `ffmpeg`: si no lo tienes, la pestaña **VÍDEO** del mezclador lo instala con un botón.

## Vídeo y efectos

En **VÍDEO** ves el vídeo de cada canción, la transición entre los dos platos y **Ventana aparte**, que abre solo el vídeo que se reproduce, para otra pantalla o el proyector. **Configuración → Efectos** sirve para crear efectos de imagen y de sonido uniendo otros, y en la **Tienda** hay más, gratis.

También puedes traer un efecto de imagen en un archivo `.glsl`. Dentro va solo el cuerpo: `p` es el punto, `src(p)` el color, `amt` la fuerza, `beat` el pulso y `time` los segundos.

    // Rojo puro
    return mix(src(p), vec3(1.,0.,0.), amt);

## Sampler y teclado

Suelta una canción o un sonido sobre un pad del **Sampler** para usarlo ahí. Con el teclado, reproducir, cue, parar y sync tienen una sola tecla cada uno y actúan sobre el plato seleccionado; con Tab cambias de plato. Se ajustan en **Configuración → Teclado**.

Ahí también puedes escribir comandos y darles una tecla. Se unen con `&`, se eligen con `? :` y `while_pressed` los limita a mientras mantienes la tecla:

    deck 1 play & loop 4
    play ? stop : play
    eq_low 0% while_pressed

**Lista de comandos** los trae todos, con un ejemplo de cada uno.

## Cuadrar dos canciones

Con la canción sonando, arrastra la onda o el disco: se adelanta o se atrasa unos milisegundos sin parar. Con Shift haces scratch. En pausa se mueve libre.

Al reproducir, la canción suena tal cual, sin moverse. **Sync** iguala el tempo, y si lo pulsas con las dos sonando también cuadra el ritmo. Automix las cuadra solo.

## Automix en un solo plato

En **Automix**, **Un plato** mete la siguiente canción en el mismo plato y deja libre el otro. En la onda se ven las dos: arriba la que sale y abajo la que entra, golpe contra golpe. **Pasar** no espera al final. **Dos platos** lo hace con el crossfader, como antes.

Las ondas marcan los compases, los cues y las partes de la canción (entrada, suave, fuerte y final). Las partes se calculan por volumen, así que son una guía.

## Compilar

    cargo run --release --manifest-path native/Cargo.toml

Para compilar las APK usa JDK 17, Gradle 8.11.1, Android SDK 35, un NDK r28 y los targets de Rust `aarch64-linux-android` y `x86_64-linux-android`. Instala `cargo-ndk` para compilar la app.

    native/android/build-apk.sh
    gradle -p native/android :launcher:assembleDebug

- `native/`: la app
- `core/`: motor que abre y analiza las pistas
- `launcher/`: lo que instala y actualiza «Solo 404 Hz». Sale de [HelloScript Launcher](https://github.com/IviOlivos18/helloscript-launcher)
