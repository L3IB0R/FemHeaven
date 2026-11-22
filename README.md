# FemHeaven 🌸

Galería de imágenes para Linux: busca en boorus, mira las fotos en un visor
integrado, guarda tus favoritas y ten tu propio rincón con perfil. Hecho en
Rust + egui.

## Fuentes

| Fuente | Notas |
| --- | --- |
| **Danbooru** (por defecto) | Abierto anónimo, las 4 calificaciones |
| **Xbooru** | Abierto, mucho NSFW, dapi estilo Gelbooru |
| Safebooru | 100% abierto, solo contenido seguro |
| **e621** | Abierto, furry con NSFW |
| Yande.re | Abierto, anime general (no tiene tag «femboy») |

Búsqueda por tags (`femboy`, `hu_tao`, `cute`…), paginación, filtro de
contenido «solo seguro / todo» (**todo por defecto**) y orden
«reciente / mejor valorado». Caché de imágenes en `~/.cache/femheaven`.

## Tus datos: `~/FemHeavenData/`

Todo vive en un solo sitio ordenado, creado solo al arrancar:

```
~/FemHeavenData/
├── perfil.json      nickname, preferencias y tag de arranque
├── avatar.png       tu foto de perfil
├── favoritas/       copias de tus favoritas
├── favoritas.json   índice: tags, fuente, id, fecha
├── descargas/       todas las descargas normales
└── historial.json   últimas búsquedas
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
- **Favoritas** — todo lo que marcaste con `F`, con su ♥ en la cuadrícula.
- **Perfil** — avatar (archivo o pegado del portapapeles), nickname,
  preferencias (fuente, contenido, orden, tag de arranque), contador de
  favoritas, historial de búsquedas y la ruta de tus datos.

## Teclas

**Cuadrícula**
- `↑ ↓ ← →` — mover la celda enfocada · `Enter` — abrir
- `F` — marcar / desmarcar favorita
- `clic` — abrir en el visor
- `clic derecho` — guardar directo a disco
- `Buscar` / `Enter` en el campo — buscar
- `<` `>` — página anterior / siguiente · `⏱` — historial

**Visor**
- `←` `→` — imagen anterior / siguiente
- rueda del ratón — zoom · arrastrar — mover
- `+` `-` — zoom · `0` / `r` — reset
- `F` — favorita · `S` — guardar la imagen
- `Esc` — volver a la cuadrícula

Las descargas se guardan en `~/FemHeavenData/descargas/` con nombre
`fuente_id_tags.ext` (no duplica). Las favoritas van a
`~/FemHeavenData/favoritas/` con su índice en `favoritas.json`.

## Estado

- [x] M0 — fuentes, cuadrícula de miniaturas con hilos y caché
- [x] M1 — visor integrado (zoom, pan, navegación)
- [x] M2 — guardado a disco con nombre legible
- [x] M3 — perfil, favoritas con índice, NSFW por defecto
- [x] M4 — flechas en la cuadrícula, historial, orden por puntaje
- [ ] M5 — autocompletar tags, descarga múltiple, abrir en navegador
