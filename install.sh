#!/usr/bin/env bash
# ── FemHeaven · instalador ──────────────────────────────────────────────────
#   ./install.sh             instala en ~/.local/bin (sin sudo)
#   ./install.sh --system    instala en /usr/local/bin (pide sudo)
#   ./install.sh --dev       sólo compila en debug
#   ./install.sh --uninstall quita la instalación (binario, menú e iconos)
#   Tras instalar se ejecuta --selftest para comprobar las fuentes en vivo.
#   Tus datos (favoritas, perfil, descargas) viven en ~/FemHeavenData y NO
#   se tocan al desinstalar.
set -euo pipefail

BIN=femheaven
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MODE="user"

for arg in "$@"; do
  case "$arg" in
    --system)    MODE="system" ;;
    --dev)       MODE="debug" ;;
    --uninstall) MODE="uninstall" ;;
    -h|--help)
      sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *) echo "opción desconocida: $arg (prueba --help)"; exit 1 ;;
  esac
done

CARGO="$HOME/.cargo/bin/cargo"
[ -x "$CARGO" ] || CARGO="$(command -v cargo || true)"
if [ -z "$CARGO" ]; then
  echo "✗ no encuentra cargo. Instala Rust con:"
  echo "    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  exit 1
fi

# ── desinstalar ────────────────────────────────────────────────────────────
if [ "$MODE" = "uninstall" ]; then
  rm -f "$HOME/.local/bin/$BIN" "/usr/local/bin/$BIN" 2>/dev/null || true
  rm -f "$HOME/.local/share/applications/$BIN.desktop" \
        "/usr/local/share/applications/$BIN.desktop" 2>/dev/null || true
  for base in "$HOME/.local/share/icons/hicolor" "/usr/local/share/icons/hicolor"; do
    for n in 16 32 48 64 128 256; do
      rm -f "$base/${n}x${n}/apps/$BIN.png" 2>/dev/null || true
    done
  done
  echo "✓ FemHeaven desinstalada (tu ~/FemHeavenData se queda intacta)"
  exit 0
fi

cd "$HERE"

# ── sólo compilar ──────────────────────────────────────────────────────────
if [ "$MODE" = "debug" ]; then
  echo "› compilando en debug…"
  "$CARGO" build
  echo "✓ listo: $HERE/target/debug/$BIN   (ejecútalo con ./target/debug/$BIN)"
  exit 0
fi

echo "› compilando en release (esto tarda un poco la primera vez)…"
"$CARGO" build --release
SRC="$HERE/target/release/$BIN"
[ -x "$SRC" ] || { echo "✗ la compilación no produjo $SRC"; exit 1; }

# ── binario ────────────────────────────────────────────────────────────────
if [ "$MODE" = "system" ]; then
  DEST="/usr/local/bin/$BIN"
  echo "› instalando en $DEST (puede pedirte la contraseña)…"
  sudo rm -f "$DEST" 2>/dev/null || true
  sudo install -m 755 "$SRC" "$DEST"
else
  DEST="$HOME/.local/bin/$BIN"
  mkdir -p "$HOME/.local/bin"
  # Un symlink previo (p. ej. apuntando a target/) haría fallar install.
  rm -f "$DEST"
  install -m 755 "$SRC" "$DEST"
  case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "· aviso: ~/.local/bin no está en tu PATH; añade a ~/.bashrc:"
       echo '    export PATH="$HOME/.local/bin:$PATH"' ;;
  esac
fi

# ── entrada de escritorio ─────────────────────────────────────────────────
if [ "$MODE" = "system" ]; then
  APPS="/usr/local/share/applications"
  ICONS="/usr/local/share/icons/hicolor"
  sudo mkdir -p "$APPS" "$ICONS"
  sudo tee "$APPS/$BIN.desktop" >/dev/null <<EOF
[Desktop Entry]
Type=Application
Name=FemHeaven
GenericName=Galería de imágenes
Comment=Galería de imágenes para Linux: boorus, E-Hentai, visor y favoritas
Exec=$DEST %U
Icon=$BIN
Terminal=false
Categories=Graphics;Viewer;Photography;
Keywords=galería;imágenes;booru;E-Hentai;visor;fotos;
StartupWMClass=$BIN
StartupNotify=true
EOF
else
  APPS="$HOME/.local/share/applications"
  ICONS="$HOME/.local/share/icons/hicolor"
  mkdir -p "$APPS"
  cat > "$APPS/$BIN.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=FemHeaven
GenericName=Galería de imágenes
Comment=Galería de imágenes para Linux: boorus, E-Hentai, visor y favoritas
Exec=$DEST %U
Icon=$BIN
Terminal=false
Categories=Graphics;Viewer;Photography;
Keywords=galería;imágenes;booru;E-Hentai;visor;fotos;
StartupWMClass=$BIN
StartupNotify=true
EOF
fi

# ── iconos (desde assets/, sin dependencias) ───────────────────────────────
echo "› instalando iconos…"
for n in 16 32 48 64 128 256; do
  ORIG="$HERE/assets/iconos/$BIN-$n.png"
  [ -f "$ORIG" ] || { echo "✗ falta $ORIG (¿python3 assets/icono.py?)"; exit 1; }
  D="$ICONS/${n}x${n}/apps"
  if [ "$MODE" = "system" ]; then
    sudo mkdir -p "$D"
    sudo install -m 644 "$ORIG" "$D/$BIN.png"
  else
    mkdir -p "$D"
    install -m 644 "$ORIG" "$D/$BIN.png"
  fi
done
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICONS" 2>/dev/null || true
command -v update-desktop-database >/dev/null && update-desktop-database -q "$APPS" 2>/dev/null || true

# ── comprobación ───────────────────────────────────────────────────────────
echo "› comprobando (selftest: fuentes en vivo)…"
if "$DEST" --selftest >/dev/null 2>&1; then
  echo "✓ selftest OK"
else
  echo "· selftest no pasó (¿sin red?); se instala igual — pruébalo con: $BIN --selftest"
fi

echo
echo "✓ FemHeaven instalada en $DEST"
echo "  · ejecuta:     $BIN «femboy»"
echo "  · datos:       ~/FemHeavenData  (perfil, favoritas, descargas)"
echo "  · desinstala:  $0 --uninstall"
