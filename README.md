# FemHeaven 🌸

Galería de imágenes para Linux: busca en boorus, mira las fotos en un visor
integrado y guárdalas con una tecla. Hecho en Rust + egui.

## Fuentes

| Fuente | Notas |
| --- | --- |
| Safebooru (por defecto) | 100% abierto, solo contenido seguro |
| Danbooru | Abierto anónimo, filtro `rating:general` |
| Yande.re | Abierto, filtro `rating:safe` |

Búsqueda por tags (`femboy`, `hu_tao`, `cute`…), paginación, filtro de
contenido «solo seguro / todo». Caché de imágenes en `~/.cache/femheaven`.

## Compilar y usar

```bash
cargo build --release
./target/release/femheaven              # arranca con el tag «femboy»
./target/release/femheaven "mi tag"     # con tu tag
FH_DEBUG=1 ./target/release/femheaven   # con log de depuración
./target/release/femheaven --selftest   # prueba red + decodificado + guardado
```

## Teclas

**Cuadrícula**
- `clic` — abrir en el visor
- `clic derecho` — guardar directo a disco
- `Enter` / `Buscar` — buscar
- `<` `>` — página anterior / siguiente

**Visor**
- `←` `→` — imagen anterior / siguiente
- rueda del ratón — zoom
- arrastrar — mover la imagen
- `+` `-` — zoom · `0` / `r` — reset
- `S` — guardar la imagen
- `Esc` — volver a la cuadrícula

Las imágenes se guardan en `~/Pictures/FemHeaven/` con nombre
`fuente_id_tags.ext` (no duplica: si ya estaba, lo dice).

## Estado

- [x] M0 — fuentes, cuadrícula de miniaturas con hilos y caché
- [x] M1 — visor integrado (zoom, pan, navegación)
- [x] M2 — guardado a disco con nombre legible
- [ ] M3 — favoritos, historial, orden por puntaje, tags sugeridos
