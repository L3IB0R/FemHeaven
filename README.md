# FemHeaven 🌸

[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-ff69b4.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/L3IB0R/FemHeaven?color=ff69b4)](https://github.com/L3IB0R/FemHeaven/releases)
[![Web](https://img.shields.io/badge/web-femheaven.surge.sh-ff69b4)](https://femheaven.surge.sh)

Galería de imágenes para **Linux y Android**: busca en boorus, mira las fotos
en un visor integrado, guarda tus favoritas y ten tu propio rincón con perfil
y un feed hecho a tu gusto. Hecho en Rust + egui.

> **+18** — FemHeaven es una app de contenido para adultos. Más info y
> presentación en [femheaven.surge.sh](https://femheaven.surge.sh).

## Descargar

- **Linux (v0.9.5)** — clona el repo y ejecuta `./install.sh`, o baja el
  binario de la [última release](https://github.com/L3IB0R/FemHeaven/releases).
- **Android (APK v0.13.2)** — descarga `FemHeaven.apk` de la
  [última release](https://github.com/L3IB0R/FemHeaven/releases) y ábrelo
  en el móvil (arm64, Android 10+). Activa «instalar apps desconocidas» si
  te lo pide el sistema.

## Capturas

Búsqueda `PC` en Safebooru (contenido seguro).

| | Linux | Android |
| --- | --- | --- |
| **Galería** | <img src="docs/screenshots/linux-galeria.webp" width="420" alt="Galería Linux"/> | <img src="docs/screenshots/android-galeria.webp" width="180" alt="Galería Android"/> |
| **Visor** | <img src="docs/screenshots/linux-visor.webp" width="420" alt="Visor Linux"/> | <img src="docs/screenshots/android-visor.webp" width="180" alt="Visor Android"/> |
| **Perfil y ajustes** | <img src="docs/screenshots/linux-perfil.webp" width="420" alt="Perfil Linux"/> | <img src="docs/screenshots/android-perfil.webp" width="180" alt="Perfil Android"/> |
| **Feed** | <img src="docs/screenshots/linux-feed.webp" width="420" alt="Feed Linux"/> | |

## Dependencias

- **Rust** (edition 2024): instala con [rustup](https://rustup.rs).
- **Linux** (X11 o Wayland): bibliotecas de desarrollo de X11/Wayland y
  Vulkan/OpenGL según tu escritorio. Para compilar en Debian/Ubuntu suele
  bastar con `build-essential pkg-config libx11-dev libxi-dev libxcursor-dev
  libxrandr-dev libxkbcommon-dev libwayland-dev libvulkan-dev`.
- **Vídeo**: `ffmpeg` (decodifica los clips dentro de la app) y `mpv` o
  `ffplay` para el sonido; `xdg-open` para abrir fuera.
- **Android**: JDK 21, Android SDK + NDK 27, `cargo-apk` y
  `rustup target add aarch64-linux-android`.

```bash
# Linux: compilar e instalar
git clone https://github.com/L3IB0R/FemHeaven.git
cd FemHeaven
./install.sh
```

## Arranque

- **Splash animado** con la identidad de FemHeaven.
- **Bienvenida única** la primera vez: eliges categorías (femboys, hentai,
  futanari, yaoi, furry…), el color de la app, el fondo y si quieres ver
  contenido NSFW. *Lo que elijas no limita lo que puedes buscar* — todo se
  cambia luego en **Perfil → Tema y ajustes**, donde puedes repetir la
  bienvenida cuando quieras.

## Fuentes

| Fuente | Notas |
| --- | --- |
| **Danbooru** (por defecto) | Abierto anónimo, autocompletado de tags |
| **Xbooru** | Abierto, mucho NSFW, dapi estilo Gelbooru |
| Safebooru | 100% abierto, solo contenido seguro |
| **e621** | Abierto, furry con NSFW |
| Yande.re | Abierto, anime general (no tiene tag «femboy») |
| **todas** | Las 5 anteriores a la vez, mezcladas en redonda |
| **E-Hentai** | Cómics y doujinshi: cada tarjeta es una **galería completa** |

Con **E-Hentai** las flechas `→` `←` recorren las **páginas** de la galería
abierta (las siguientes vienen precargadas y los bloques de 20 se piden
sobre la marcha) y **al llegar a la última se queda en ella** (igual que en
la primera al retroceder): no salta a otra galería. Al abrir una tarjeta se
muestra su **vista previa** (miniatura, título, artista/subidor y tags
buscables con un toque, datos) con **continuar en la página N** si ya la
habías empezado. El botón `⤓ galería` —o la tecla `D`— **descarga la galería
completa** en `descargas/` con el progreso en el propio botón; si lo
cortas, al retomarlo sigue donde estaba porque lo ya guardado se salta.
El combo de **idioma** (`español`, `english`, `translated`…) solo aparece
con esta fuente; las URLs de imagen caducan, así que se piden siempre
frescas. **todas** no la incluye: esa opción es solo los 5 boorus. El
botón `?` de la barra explica qué trae cada fuente.

En **Perfil → Tema y ajustes → modo del visor** (también en **Perfil** en
Android) eliges **Página** (una por pantalla) o **Tira** (páginas seguidas
en vertical con scroll continuo). La Tira está disponible en Linux y Android
desde v0.9.4.

Búsqueda por tags con **autocompletado** (Danbooru), **chips** para quitar
tags de un clic, **Enter busca lo escrito**, filtro de contenido
«solo seguro / todo» (**todo por defecto**) y orden «reciente / mejor
valorado». El buscador arranca **vacío**: pulsar Buscar sin tags (o borrar
los últimos) explora lo más reciente de la fuente. Caché de imágenes en
`~/.cache/femheaven`.

### Páginas

- `<` `>` de arriba · **salto directo** con «ir a nº» · `PageUp` / `PageDown`.
- **Salto directo de página** en todas las fuentes: en Android, la fila fija
  de Buscar con `pág N`, campo `ir a…` y botón `ir` (también Enter); en
  escritorio, `ir a: nº` y botón `ir`. En E-Hentai (25 galerías por página)
  el salto recorre en segundo plano la cadena `next=` con progreso
  (`saltando a página 10… (4/10)`), pausa de cortesía y caché de todos los
  cursores intermedios (tope de 100 páginas). En el resto de fuentes
  (40 resultados por página) el salto es directo. Si pides más páginas de
  las que existen, te deja en la última y lo avisa.

### Búsqueda avanzada (⚙)

Puntaje mínimo, ocultar vídeos y excluir tags — se aplica en tu equipo
después de buscar.

## Feed personalizado

La pestaña **Feed** mezcla en ronda tus **categorías** y **artistas**
(por ejemplo `tokifuji`) desde la fuente que tengas elegida. Se edita en
**Perfil → Tu feed** y nada de eso limita lo que puedes buscar en Galería.

Si dejaste una galería de E-Hentai a medias, arriba del Feed aparece
**«seguir leyendo»**: carrusel con miniatura, título, barra de progreso y
página (`pág N/M`) y una `×` para quitarla. Al pulsarla se reabre la galería
por esa misma página (también en Linux desde v0.9.4).

## Vídeos

Los `webm`/`mp4` que se cuelan en los resultados se reproducen **dentro de
la propia aplicación**. En Linux, ffmpeg decodifica el archivo a ritmo real y
cada fotograma se sube a una textura de egui, mientras el sonido lo pone un
reproductor **sin ventana** (mpv `--no-video`, o ffplay `-nodisp` si no hay
mpv). En **Android** se usa el `MediaPlayer` del sistema sobre una
`SurfaceTexture` (textura OES) pintada en el visor: el vídeo se ve y suena
dentro de la app, sin abrir nada externo. Los MP4 con cabecera `iso5`/`ctts`
raros (muxer de Twitter) se normalizan al descargar para que el teléfono los
acepte; si un formato no se puede reproducir, el visor lo dice con un aviso
claro en vez de quedarse en negro o cerrarse. El botón 💾 guarda el vídeo en
la Galería del teléfono (`Movies/FemHeaven`) solo cuando se pulsa.

En el visor de un vídeo:

- `Espacio` o el botón ▶ — pausa / reanuda · botón de mute.
- **Barra de progreso** — clic en cualquier punto para saltar, con el
  tiempo en `mm:ss`.
- `⋯` — abrirlo **fuera** de la app: reproductor por defecto del sistema,
  mpv o ffplay (el botón solo aparece en los vídeos).
- Al cerrar la app o cambiar de imagen, ffmpeg y el reproductor de audio
  mueren con ella: nunca queda nada sonando en segundo plano.

## Android (APK táctil)

La misma app, con la interfaz **rediseñada para el dedo** (la de escritorio
sigue intacta):

- **Barra inferior** con cuatro secciones: 🏠 Feed · 🔍 Buscar · ⭐ Favoritas ·
  ⚙ Perfil.
- **Cuadrícula** a dos columnas (tres en pantallas grandes) y **visor
  inmersivo** a pantalla completa: pellizco para acercar, doble toque para
  ampliar, arrastre lateral para cambiar de página y toque central para
  ocultar las barras.
- **Toque largo** en una tarjeta abre su hoja: abrir · favorita · guardar.
- **Atrás** con el gesto desde el borde o la tecla del sistema: cierra la
  vista previa, la hoja, el visor y al final deja salir a Android.
- **Seguir leyendo**: carrusel en el Feed con lo que estabas leyendo; al
  tocarlo se abre la galería por esa misma página. La **Tira** acepta
  toques en su barra de progreso para saltar y está también en Linux
  (v0.9.4).
- **Guardar** deja la imagen en la **Galería del teléfono**
  (`Pictures/FemHeaven`); los vídeos se reproducen dentro de la app y 💾 los
  guarda en `Movies/FemHeaven` (solo al pulsarlo). «Abrir fuera» sigue
  disponible como recurso manual en el visor.
- Paquete `com.akaomi.femheaven`, `minSdk 29`, solo permiso `INTERNET`,
  pantalla completa y arm64.

```bash
export JAVA_HOME=~/Android/jdk-21.0.13.1+2
export ANDROID_HOME=~/Android/sdk
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.0.12077973
export PATH=$JAVA_HOME/bin:$PATH
cargo apk build --lib --release --target aarch64-linux-android
adb install -r target/release/apk/FemHeaven.apk
```

Para firmar tu propio APK, añade a tu copia local de `Cargo.toml` (sin
subirla) el bloque de firma con tu keystore:

```toml
[package.metadata.android.signing.release]
path = "ruta/a/tu-keystore.jks"
keystore_password = "tu-contraseña"
```

Los datos viven en el almacenamiento interno de la app
(`/data/user/0/com.akaomi.femheaven/files/FemHeavenData`).

## Tus datos: `~/FemHeavenData/`

```
~/FemHeavenData/
├── perfil.json       nickname, preferencias, tema, stats y ajustes
├── avatar.png        tu foto de perfil
├── favoritas/        copias de tus favoritas
├── favoritas.json    índice: tags, fuente, id, fecha
├── colecciones.json  colecciones antiguas (se conserva sin mostrarse)
├── lecturas.json     progreso de lectura (últimas 30 galerías)
├── exportaciones/    imágenes exportadas con ratio/resolución
├── descargas/        todas las descargas normales
└── historial.json    últimas búsquedas
```

## Instalación

```bash
./install.sh             # ~/.local/bin + menú + iconos (sin sudo)
femheaven                # ya en tu PATH: arranca explorando recientes
femheaven "anime"        # o arranca con un tag concreto
```

| Modo | Qué hace |
| --- | --- |
| `./install.sh` | release en `~/.local/bin`, entrada de menú e iconos |
| `./install.sh --system` | igual, pero en `/usr/local/bin` (pide sudo) |
| `./install.sh --dev` | sólo compila en debug |
| `./install.sh --uninstall` | quita binario, menú e iconos — tus datos se quedan |

Al terminar corre `--selftest` para comprobar las fuentes en vivo. Los
iconos (16–256) están en `assets/iconos/`; si cambias el diseño maestro
`assets/femheaven.png`, regenera los tamaños con `python3 assets/icono.py`.

## Compilar a mano

```bash
cargo build --release
./target/release/femheaven              # arranca con tu tag de perfil
./target/release/femheaven "mi tag"     # con tu tag
FH_DEBUG=1 ./target/release/femheaven   # con log de depuración
./target/release/femheaven --selftest   # prueba las 6 fuentes + datos
```

## Pestañas

- **Galería** — búsqueda, cuadrícula y visor.
- **Feed** — tu contenido personalizado (categorías + artistas).
- **Favoritas** — lo que marcaste con `F`, con colecciones y pase de
  diapositivas.
- **Perfil** — avatar, nickname, preferencias, **Tu feed**, **Tema y
  ajustes**, **Exportar**, historial, **Estadísticas** y la ruta de tus
  datos.

## Favoritas y exportación

- `F` marca / desmarca · el visor de favoritas tiene **⤓ exportar**.
- **Solo dentro del perfil** (Perfil → Exportar): formato
  `original / 9:16 / 1:1 / 16:9`, resolución `original / 720p / 1080p /
  1440p / 4K` y «exportar todas». Por defecto todo se guarda tal cual.
- **▶ pase de favoritas**: pase automático cada 3 segundos.
- Las **colecciones** dejaron de mostrarse en v0.9.3: tus favoritas siguen
  intactas y el archivo antiguo se conserva en `colecciones.json`.

## Teclas

**Cuadrícula**
- `↑ ↓ ← →` — mover la celda enfocada · `Enter` — abrir
- `PageUp` / `PageDown` — página anterior / siguiente
- `F` — marcar / desmarcar favorita
- `clic` — abrir en el visor · `clic derecho` — guardar directo a disco
- `Enter` en el campo — buscar lo escrito · `⏱` — historial · `⚙` — avanzada

**Visor**
- `←` `→` — imagen anterior / siguiente (en E-Hentai: página de la
  galería —las siguientes vienen precargadas—; al llegar a la última o a
  la primera se queda en ella, sin saltar a otra galería). En **Tira**
  `←` `→` saltan a la página anterior / siguiente y la rueda desplaza
- rueda del ratón — zoom · arrastrar — mover
- `+` `-` — zoom · `0` / `r` — reset
- `F` — favorita · `S` — guardar la imagen
- `D` — descargar la galería completa (E-Hentai; otra vez para cortar)
- `Espacio` o `K` — pausa / reproducir · `M` — silencio
- `J` / `L` — saltar 10 s atrás / adelante · clic en la barra — saltar
- `⋯` — abrir el vídeo fuera (reproductor del sistema / mpv / ffplay)
- `Esc` — volver

## Estado

- [x] M0 — fuentes, cuadrícula de miniaturas con hilos y caché
- [x] M1 — visor integrado (zoom, pan, navegación)
- [x] M2 — guardado a disco con nombre legible
- [x] M3 — perfil, favoritas con índice, NSFW por defecto
- [x] M4 — flechas en la cuadrícula, historial, orden por puntaje
- [x] M5 — autocompletado de tags, chips, salto de página
- [x] M6 — vídeos con fotograma y mpv, feed personalizado
- [x] M7 — splash + bienvenida única, exportación 9:16, colecciones,
      slideshow, tema, estadísticas y búsqueda avanzada
- [x] M14+M15 — escala tipográfica global, tarjetas y aire, cuadrícula
      justificada sin franjas y bienvenida con 24 categorías
- [x] M16 — perfil en columna centrada: cabecera con avatar grande, stats
      en píldoras y cada bloque en su tarjeta
- [x] M17 — el vídeo se reproduce **dentro** de la app (ffmpeg + audio sin
      ventana) con controles en el visor y apertura externa opcional
- [x] M18 — v0.4: README, versión 0.4.0 y release
- [x] M19 — la favorita ya no expulsa del visor y la cuadrícula sin
      tooltips que la tapaban
- [x] M20 — filtros plegables (▸) y pantalla completa con F11 / `⛶`
- [x] M21 — «todas las fuentes» (las 5 mezcladas en redonda) y ayuda `?`
- [x] M22 — E-Hentai: galerías completas leídas como cómics (flechas
      sobre sus páginas, idioma con combo propio)
- [x] M23 — v0.5: `install.sh` (user / --system / --dev / --uninstall),
      iconos en `assets/` e instalación en el README
- [x] M24 — precarga en E-Hentai: las siguientes páginas se bajan por
      adelantado (→ y ← al instante) y el bloque `?p` se pide solo
- [x] M25 — descarga completa de la galería (botón `⤓` / tecla `D`) con
      progreso, reanudación por disco y bloques pedidos solos
- [x] M26 — vídeos más sólidos: feed con reintento (ya no sale «0
      resultados» por un tumba de red), barra de progreso al traer el
      archivo, pausar durante la descarga ya no lo tumba y atajos
      `J` `K` `L` `M`
- [x] M27 — v0.6: versión 0.6.0 y UA `FemHeaven/0.6`
- [x] M28 — Android: base `cdylib` + `cargo apk` y UI táctil nueva
      (cinco secciones, visor inmersivo, gestos)
- [x] M29 — guardar en la **Galería** del teléfono vía MediaStore
- [x] M30 — vídeos: se descargan, quedan en `Movies/FemHeaven` y se abren
      con el reproductor del sistema (`Intent.ACTION_VIEW`)
- [x] M31 — pulido táctil: toque largo con hoja de opciones, swipe de
      página acumulado, botón «abrir vídeo» y tarjetas con id estable
- [x] M32 — v0.7: versión 0.7.0, icono del lanzador y firma propia del APK
- [x] M33 — v0.7.1: sin marco blanco al deslizar la cuadrícula (el
      «hover» del dedo ya no pinta borde en el móvil), precarga más
      amplia en las galerías (4 páginas, 3 en vuelo) y páginas que se
      cambian sin esperar a la anterior; el 💾 de una tarjeta guarda la
      última página leída (numerada `-pNNN`) en vez de la portada
- [x] M34 — v0.8: precarga de 8 páginas y petición del bloque siguiente
      con margen (sin parones al cruzar de bloque), modo **Tira** para
      leer galerías en scroll vertical continuo, ajustes con aspecto de
      app Android (cabecera con avatar, tarjetas, filas y hojas
      modales), sin barra blanca en el carrusel de fuentes, sin avisos
      técnicos de carga en el móvil y hoja del toque largo con × y
      cierre al tocar fuera
- [x] M35 — v0.9: **atrás** por gesto de borde y tecla física (hojas →
      visor → colección → feed, con Android saliendo solo en la raíz),
      caché con **poda LRU de 800 MB** y tarjeta de datos reales,
      **colecciones** desde la hoja (✓ para añadir/quitar, crear con la
      imagen dentro), **apariencia** con 6 acentos y 3 fondos, guardado
      **idempotente** en la Galería (sin duplicar) y esqueletos
      animados al cargar
- [x] M36 — **continuar leyendo**: carrusel con miniaturas, título a dos
      líneas, barra de progreso y × para olvidar; al tocarlo reabre la
      galería en esa página (saltando de bloque si hace falta).
      Selección de página en la tira y salto desde su barra táctil.
      Enlaces de E-Hentai pegados abren la galería directa
- [x] M37 — remate visual: fundido de página al aparecer (visor y tira),
      píldora que se desliza en la barra inferior, asa en las hojas y
      esquinas más suaves
- [x] M38 — v0.9.1: **carga arreglada**. Cuando un nodo de imágenes de
      E-Hentai está caído, la app reintenta con el token `nl` de la
      propia página (antes se quedaba en «cargando» para siempre). Las
      precargas van en paralelo (hasta 3) y la tira avisa con una
      **pastilla «cargando n/9»** que desaparece al terminar y se oculta
      en pantalla completa. Si una página falla de verdad, dice
      «no se pudo cargar · toca para reintentar» en vez de dejar la
      miniatura borrosa. El salto de la tira se mantiene fijo mientras
      llegan las imágenes y abrir una tarjeta usa su **id**, no su
      posición (si el listado se refresca, abre el contenido correcto)
- [x] M47 — v0.11.0: **lavado de cara completo en Android** y arreglos.
      Hojas modales de verdad (Filtrar, ajustes, opciones, ficha E-Hentai,
      avatar y copias): cortina oscura detrás y tocar fuera cierra, sin
      «filtro negro». Los filtros se aplican al instante y relanzan
      Feed/Buscar (contenido, orden, fuente, puntuación mínima, excluir
      tags, Solo HD, Restablecer); «Mejor valorado» real en boorus y
      desactivado con nota en E-Hentai. Inicio arranca en el Feed con tus
      ajustes y la búsqueda se pide al entrar en Buscar. Nuevo origen
      **Video**: solo vídeos de Danbooru, Xbooru, e621 y Yande.re (fuera
      E-Hentai y Safebooru), con placeholder propio y filtros de vídeo
      (puntuación mínima, solo HD ≥ 1280, excluir tags). Orígenes
      rediseñados en píldoras con icono vectorial y hoja «Fuente por
      defecto» con descripción y círculo de selección. Paginación `‹ pág
      N ›` + campo `Ir a…`, favoritas ordenadas por más reciente, avatar
      desde la galería del teléfono (con permiso) o tus favoritas —anillo
      y chapita de cámara— y fila «Foto de perfil». Copias de seguridad
      en Perfil → Datos: exportar `.zip` en `Descargas/FemHeaven/` (perfil,
      favoritas, imágenes, avatar, colecciones, lecturas e historial) e
      importar con confirmación que reemplaza todo y recarga al instante.
      Repaso visual: splash con logo vectorial, visor con iconos
      vectoriales (pausa/play/silencio/reintentar), pastilla de carga,
      estados vacíos y bienvenida sin emojis en Android
- [x] M46 — v0.10.0: **lavado de cara visual en Android** (estilo
      Pinterest, con los colores de siempre). Pantalla completa inmersiva
      de borde a borde —barras del sistema ocultas y respeto al corte de
      cámara—, cuadrícula **masonry** de proporción natural en Feed, Buscar
      y Favoritas, tarjetas imagen-first redondeadas con título y acciones
      debajo, dock inferior flotante con iconos vectoriales, buscador en
      píldora con chips deslizables, hojas inferiores («Filtrar por»,
      ajustes, opciones y ficha E-Hentai con portada, artista/subidor y
      tags buscables), perfil y ajustes renovados, visor con barras de
      cristal y píldoras de acción, y avisos flotantes en píldora. En
      escritorio no cambia la interfaz (la ficha E-Hentai mantiene su
      tarjeta centrada)
- [x] M48 — v0.12.0: **pulido de fluidez y avisos en Android**.
- [x] M53 — v0.13.2: **buscador despejado (Android)**.
  El campo de texto del buscador cedía espacio al botón de la lupa y
  quedaba tapado por él; ahora cada uno ocupa su sitio, con la «×» para
  vaciar lo escrito visible a la derecha del campo y el botón de buscar
  alineado al borde sin solaparse.
- [x] M52 — v0.13.1: **arreglos de la ficha E-Hentai y buscador (Android)**.
  La hoja de vista previa de E-Hentai ahora mide su alto desde el primer
  fotograma (asa + desplazamiento + pie), así que el botón «Abrir galería»
  queda visible y pulsable de una vez, sin tener que tocar la ficha antes.
  El buscador incorpora una «×» a la derecha para vaciar lo escrito con un
  toque. Se quitó el menú de toque largo sobre las tarjetas de galería:
  las opciones siguen en el botón «···» y tocar la tarjeta abre directo.
- [x] M51 — v0.13.0: **cabecera ligera en Home y Buscar (Android)**.
  En lugar de mostrar todos los chips de orígenes y todo el historial, la
  cabecera tiene un botón de **Origen** (muestra la fuente actual y abre
  una hoja para elegir otra) y, en Buscar, un botón de **Recientes** (abre
  una hoja con las últimas búsquedas). El salto de página ya no ocupa
  sitio: se toca «pág N» en el paginador y se abre una hoja para escribir
  la página, dejando las flechas de anterior/siguiente siempre a mano.
- [x] M50 — v0.12.2: **cabecera de Home y Buscar arreglada (Android)**.
  La franja superior (buscador, chips de orígenes e historial) ahora mide
  su altura real y el contenido empieza justo debajo: se acabó el
  solapamiento con «Seguir leyendo» y la cuadrícula cuando los chips se
  envuelven en varias filas.
- [x] M49 — v0.12.1: **paginación compacta, scroll fluido y solo vídeos reproducibles (Android)**.
  Salto de página mini siempre visible a la izquierda de «‹ pág N ›»
  (sin barra grande). Controles del vídeo reubicados sobre el dock de
  acciones (sin pisarse). Home sin texto «Inicio» y cabecera más
  compacta; chips/orígenes e historial envueltos (sin scroll horizontal
  que atascara el gesto vertical) y cuadrícula virtualizada para más
  fluidez. Vídeos filtrados a formatos reproducibles (mp4/webm/m4v) y
  los que fallan se marcan para no volver a mostrarse.
      Inicio sin buscador (queda solo en Buscar) y con más aire entre el
      campo y la lupa. Carrusel de orígenes más suave. Toque largo más
      lento (900 ms, con margen de movimiento reducido) para no abrir la
      hoja al hacer scroll. La carga de vídeo se ve por encima de la
      carátula: velo oscuro + tarjeta con spinner, texto, barra sólida y
      porcentaje. Perfil ya no muestra la ruta interna de datos y gana la
      fila «Filtros de búsqueda» (la píldora de filtros sale de Buscar).
      Paginación más limpia: las flechas siguen igual y tocar «pág N»
      abre un salto compacto (no la fila grande). En la vista previa de
      E-Hentai las etiquetas se pliegan tras «Ver etiquetas (N)». Al
      guardar, aviso visual claro sin rutas: «Guardado en tu galería ✦» o
      «Ya estaba en tu galería ✦» (incluidos vídeos ya descargados, como
      los que se volvían a pedir). Toasts de estado más visuales (icono +
      animación, resultados y páginas legibles) y menos repintados durante
      el scroll para que el deslizamiento se sienta más fluido.
- [x] M45 — v0.9.9: **salto directo de página** en todas las fuentes. En
      Android, fila fija en Buscar con `pág N`, campo `ir a…` y botón `ir`
      (también Enter); en escritorio se arregla `ir a: nº` con botón `ir`.
      En E-Hentai el salto recorre la cadena `next=` con pausa de cortesía,
      muestra el progreso (`saltando a página 10… (4/10)`), guarda todos
      los cursores intermedios en caché y, si te pasas, se queda en la
      última página con aviso. Tope de 100 páginas en E-Hentai
- [x] M44 — v0.9.8: **el buscador arranca vacío**. Se quitó «femboy» como
      tag impuesto por defecto al abrir la app (también se limpia una vez
      en perfiles antiguos que lo tuvieran guardado); pulsar Buscar sin
      tags explora lo más reciente de la fuente. La web oficial estrena el
      logo de FemHeaven en lugar del avatar de gato
- [x] M43 — v0.9.6 / v0.9.7: **vídeos de boorus dentro de la app en
      Android**: se descargan a la caché privada y se reproducen con
      `MediaPlayer` + `SurfaceTexture` en el visor (pausa, seek, mute y 💾
      para guardar en `Movies/FemHeaven`). Se arregló la textura OES y la
      excepción JNI pendiente que cerraba la app al fallar un vídeo. Los MP4
      del muxer de Twitter (`iso5`/`ctts`) se normalizan in situ en Rust al
      descargar y antes de abrirlos; si un formato falla, el visor muestra
      un aviso claro sin crash. WebM VP8/VP9 (4:2:0) van dentro
- [x] M42 — v0.9.5: **paginación de E-Hentai arreglada** en Android y
      Linux. El botón **«más resultados ›»** (y las flechas de página en
      escritorio) oculta la tanda actual y muestra la siguiente: ahora se
      pide con el cursor `next=` real de E-Hentai (el id de la última
      galería del bloque) en vez de `next=25 * página`, que devolvía el
      listado vacío. El botón se oculta cuando ya no hay más páginas
- [x] M41 — v0.9.4 (Linux): **paridad de escritorio con Android**: el
      modo **Tira** (scroll vertical continuo de las páginas de E-Hentai),
      el carrusel **«seguir leyendo»** en el Feed y el ajuste **modo del
      visor (Página / Tira)** en Perfil llegan al escritorio. El APK
      Android se mantiene en v0.9.3 (su interfaz táctil no cambia)
- [x] M40 — v0.9.3: en E-Hentai las flechas **se quedan en la última
      página** (y en la primera) al llegar al borde: ya no saltan a otra
      galería. La vista previa ofrece **continuar en la página N** si ya
      habías empezado (o «desde el principio»). Se retiraron las
      **colecciones** de la interfaz (pestaña, barra de Favoritas y hoja):
      la barra móvil queda en cuatro secciones; tus favoritas y el archivo
      `colecciones.json` se conservan intactos
- [x] M39 — v0.9.2: **vista previa de galerías E-Hentai** al tocar una
      tarjeta: miniatura, título, artista y subidor buscables con un
      toque (búsqueda `artist:` / `uploader:` en E-Hentai), datos
      (páginas, nota, favoritos, idioma, tamaño, fecha) y tags también
      buscables. La **tira estrena pantalla completa** (un toque en la
      página oculta barras e indicador), se quitó la selección cian y el
      botón de flecha de descarga completa: queda un solo 💾 que guarda
      la página enfocada (en página) o la primera visible (en tira), con
      aviso visible dentro del visor

## Licencia

[MIT](LICENSE) © 2026 L3IB0R.

FemHeaven no aloja imágenes: es un cliente para las APIs públicas de cada
booru y para E-Hentai. El contenido pertenece a sus autores y cada fuente
tiene sus propias normas; la app es solo para uso personal y +18.
