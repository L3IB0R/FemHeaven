#!/usr/bin/env python3
"""Regenera los tamaños del icono de FemHeaven desde assets/femheaven.png.

Uso:  python3 assets/icono.py            # escribe assets/iconos/*.png
      python3 assets/icono.py --instala  # además los copia a hicolor

El maestro es el PNG de 256x256 (flor rosa sobre fondo oscuro). Si algún
día cambia el diseño, basta con reemplazar ese archivo y correr esto.
"""
import pathlib
import sys

from PIL import Image

TAMANOS = (16, 32, 48, 64, 128, 256)
AQUI = pathlib.Path(__file__).resolve().parent
MAESTRO = AQUI / "femheaven.png"
SALIDA = AQUI / "iconos"


def main() -> None:
    img = Image.open(MAESTRO).convert("RGBA")
    SALIDA.mkdir(exist_ok=True)
    for n in TAMANOS:
        # LANCZOS con el maestro siempre: sin encadenar reescalados.
        t = img.resize((n, n), Image.LANCZOS)
        destino = SALIDA / f"femheaven-{n}.png"
        t.save(destino, optimize=True)
        print(f"✓ {destino.name} ({n}x{n})")

    if "--instala" in sys.argv:
        base = pathlib.Path.home() / ".local/share/icons/hicolor"
        for n in TAMANOS:
            d = base / f"{n}x{n}" / "apps"
            d.mkdir(parents=True, exist_ok=True)
            t = img.resize((n, n), Image.LANCZOS)
            t.save(d / "femheaven.png", optimize=True)
            print(f"→ hicolor/{n}x{n}/apps/femheaven.png")


if __name__ == "__main__":
    main()
