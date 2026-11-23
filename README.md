# FemHeaven 🌸

Galería de imágenes para Linux: busca en boorus, mira las fotos en un visor
integrado, guarda tus favoritas y ten tu propio rincón con perfil y un feed
hecho a tu gusto. Hecho en Rust + egui.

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

Búsqueda por tags con **autocompletado** (Danbooru), **chips** para quitar
tags de un clic, **Enter busca lo escrito**, filtro de contenido
«solo seguro / todo» (**todo por defecto**) y orden «reciente / mejor
valorado». Caché de imágenes en `~/.cache/femheaven`.

### Páginas

- `<` `>` de arriba · **salto directo** con «ir a nº» · `PageUp` / `PageDown`.

### Búsqueda avanzada (⚙)

Puntaje mínimo, ocultar vídeos y excluir tags — se aplica en tu equipo
después de buscar.

## Feed personalizado

La pestaña **Feed** mezcla en ronda tus **categorías** y **artistas**
(por ejemplo `tokifuji`) desde la fuente que tengas elegida. Se edita en
**Perfil → Tu feed** y nada de eso limita lo que puedes buscar en Galería.

## Vídeos

Los `webm`/`mp4` que se cuelan en los resultados muestran su **primer
fotograma** en el visor (ffmpeg) y se reproducen con **mpv con sonido**
(`Espacio` o el botón ▶; si no hay mpv, usa ffplay).

## Tus datos: `~/FemHeavenData/`

```
~/FemHeavenData/
├── perfil.json       nickname, preferencias, tema, stats y ajustes
├── avatar.png        tu foto de perfil
├── favoritas/        copias de tus favoritas
├── favoritas.json    índice: tags, fuente, id, fecha
├── colecciones.json  carpetas temáticas de favoritas
├── exportaciones/    imágenes exportadas con ratio/resolución
├── descargas/        todas las descargas normales
└── historial.json    últimas búsquedas
```

## Compilar y usar

```bash
cargo build --release
./target/release/femheaven              # arranca con tu tag de perfil
./target/release/femheaven "mi tag"     # con tu tag
FH_DEBUG=1 ./target/release/femheaven   # con log de depuración
./target/release/femheaven --selftest   # prueba las 5 fuentes + datos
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
- **Colecciones**: crea carpetas en la barra de Favoritas, mete imágenes
  con «esta imagen →» y filtra con «ver:».
- **▶ pase de favoritas**: pase automático cada 3 segundos.

## Teclas

**Cuadrícula**
- `↑ ↓ ← →` — mover la celda enfocada · `Enter` — abrir
- `PageUp` / `PageDown` — página anterior / siguiente
- `F` — marcar / desmarcar favorita
- `clic` — abrir en el visor · `clic derecho` — guardar directo a disco
- `Enter` en el campo — buscar lo escrito · `⏱` — historial · `⚙` — avanzada

**Visor**
- `←` `→` — imagen anterior / siguiente
- rueda del ratón — zoom · arrastrar — mover
- `+` `-` — zoom · `0` / `r` — reset
- `F` — favorita · `S` — guardar la imagen
- `Espacio` — reproducir vídeo (si lo es) · `Esc` — volver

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
