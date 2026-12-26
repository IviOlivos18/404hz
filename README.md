# 404 Hz

Mezclador de DJ de dos platos. La edición principal es la de escritorio para macOS, Windows y Linux.

    npm install
    npm run core       # compila el motor en Rust (necesita cargo; sin él la app funciona, más lenta)
    npm start          # app de escritorio
    npm run dist       # instalador para el sistema en el que lo ejecutas

También funciona abriendo `index.html` en Chrome o Edge.

El botón **Pro** abre el menú de vistas (Pro, Esencial, Biblioteca y Vídeo): elige qué paneles se ven, la altura de las ondas y el estilo de los discos. A su izquierda va tu nombre de DJ, que se añade a las grabaciones. En **Menú** están Sandbox, Cuantizar, Automix, Controlador, Audio, Teléfono y Grabar. En la app de escritorio, **CPU** muestra el porcentaje usado por los procesos de 404 Hz.

Arrastra los discos o las ondas con el ratón para mover la pista. **Tab** cambia de plato activo, Espacio lo reproduce, Intro carga en él la pista elegida y ← → lo mueven un pulso. El resto de teclas están en **Configuración → Teclado**.

A la izquierda de la biblioteca están las carpetas: listas, búsquedas guardadas, discos del equipo y plataformas. Fija una carpeta con ☆ para tenerla arriba y dale un color con clic derecho; los colores de la interfaz se cambian en el menú **Pro**. El buscador se cierra al cargar una pista o con Esc. El calendario de la cabecera abre la **Agenda**: música, Automix, grabación o avisos a una hora, con la app abierta. El buscador admite filtros como `bpm:120-128 tono:mim`. En **Sampler**, crea un banco para usar tus archivos o capturar loops de los platos.

Arrastra pistas a **Preparación** para tenerlas a mano o a **Automix** para reproducirlas en orden. Ambas listas se guardan al cerrar 404 Hz. Usa **Preescuchar** para oír la pista seleccionada por los audífonos. En el panel de ondas puedes elegir **Capas**, **Espectro** o **Pulsos**.

Abre la pestaña **YouTube** en la biblioteca para buscar videos musicales por título o pegar un enlace. La búsqueda prioriza videos oficiales, audio oficial y canciones publicadas por artistas, y omite resultados de conciertos, entrevistas y reseñas. Arrastra cualquier resultado al plato A o B, a una lista o a Automix, o pulsa A/B: 404 Hz baja su audio con yt-dlp y lo guarda para la próxima vez. También puedes enlazar un archivo de tu equipo. **Configurar yt-dlp** permite indicar la ruta del ejecutable.

En **Audio**, configura los audífonos y carga una pista. Pulsa **Sandbox** para ensayar por audífonos y ver el avance del master en vivo. Al pulsar **Salir de Sandbox**, vuelves a los platos en su posición en vivo. Los cambios de mezcla y hot cues del ensayo se descartan. Cierra el vídeo y detén Automix antes de entrar.

## 404 Hz móvil

La edición móvil usa el motor de audio en Rust de `native/`. En vertical muestra los dos platos apilados y en horizontal, si hay espacio, los pone lado a lado. Gira con el dedo sobre el borde de un disco para mover la pista o hacer scratch. En **Biblioteca** puedes importar audio, elegir el plato de destino y cargar una pista. Abre **Controles del plato** para ver Sync, loops, hot cues y ajustes del canal. En **Audio** puedes ajustar el master y habilitar la preescucha cuando usas un divisor estéreo.

Para usar Android como mando, conecta ambos dispositivos a la misma red local. En Electron abre **Menú → Teléfono**. En el escritorio nativo, abre el icono de teléfono y pulsa **Activar en el teléfono**. En Android toca **Escritorio → Escanear QR**, autoriza la cámara y escanea el código que aparece en la computadora. También puedes pegar el enlace. El QR se lee en el teléfono y la conexión funciona por la red local aunque el Wi-Fi no tenga Internet. Toca **Desconectar** para volver a la mezcla del teléfono.

En **Biblioteca → YouTube**, busca videos musicales por título o pega un enlace y elige **A** o **B**. También puedes usar **Arrastrar** y soltar el resultado en uno de los platos de la pantalla. 404 Hz baja el audio de cualquier resultado y lo guarda con la biblioteca móvil. Android busca dentro de la categoría **Videos musicales** de YouTube Music. También puedes buscar en YouTube y usar **Compartir → 404 Hz**. La vista previa de escritorio busca metadatos con `yt-dlp`.

Para revisar la interfaz táctil desde el escritorio, ejecuta:

    cargo run --release --manifest-path native/Cargo.toml -- --mobile

Para generar un APK de prueba de Android 8 o superior, usa JDK 17, Gradle 8.11.1, Android SDK 35, Build Tools 35 y un NDK r28 o posterior. Con el SDK y el NDK configurados, ejecuta:

    rustup target add aarch64-linux-android x86_64-linux-android
    cargo install cargo-ndk --locked
    native/android/build-apk.sh

El script genera `native/android/app/build/outputs/apk/debug/app-debug.apk` para ARM64 y emuladores x86-64.

El [Launcher para Android](https://github.com/IviOlivos18/404hz/releases/tag/android) descarga e instala la edición móvil de 404 Hz. Android pide autorización para instalar desde el Launcher y muestra la confirmación. Con 404 Hz instalado, puedes abrirlo desde el Launcher sin Internet. Para compilar el Launcher por separado, ejecuta `gradle -p native/android :launcher:assembleDebug` en el mismo entorno de Android.

Los instaladores de los tres sistemas se generan en GitHub Actions (`.github/workflows/build.yml`):
súbelo a un repositorio y lanza el flujo "Instaladores". No van firmados: macOS y Windows
mostrarán un aviso al abrirlos hasta que añadas tus certificados.

| Archivo | Qué hace |
|---|---|
| `worklet.js` | Reproducción, scratch, loops y key lock en el hilo de audio |
| `worker.js` | BPM, rejilla, tonalidad, onda y pistas demo |
| `engine.js` | Canales, efectos, mezcla, cascos, sampler y grabación |
| `video.js` | Mezcla y efectos de vídeo (WebGL) |
| `store.js` | Catálogo de la tienda: añade aquí efectos, visuales, packs y temas |
| `midi.js` | Controladores: perfiles, aprendizaje y luces |
| `linux-audio.js`, `preload.js` | Audífonos del controlador (canales 3-4) en Linux |
| `sources.js` | iTunes/Apple Music, listas M3U y búsqueda de metadatos de YouTube (yt-dlp) |
| `native/` | Nueva app entera en Rust, en construcción. `cd native && cargo run --release` |
| `core/`, `core.js` | Motor en Rust: abre, remuestrea y analiza MP3, FLAC, WAV, AIFF y OGG. `npm run core` lo compila |
| `catalogs.js` | Jamendo, ccMixter e Internet Archive, solo con licencia libre |
| `disk.js` | Carpetas del equipo |
| `browser.js` | Árbol de carpetas, búsqueda, plataformas y vistas |
| `sampler.js`, `jog.js` | Bancos de sonidos y dibujo de los discos |
| `schedule.js` | Agenda |
| `settings.js` | Configuración y teclado |
| `remote.js`, `remote.html` | Mando desde el teléfono por la red local |
| `library.js`, `app.js` | Biblioteca e interfaz |
