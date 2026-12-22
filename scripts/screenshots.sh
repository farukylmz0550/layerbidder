#!/usr/bin/env bash
# Capture Flathub-ready screenshots of every LayerBidder page.
#
# Uses XWayland (GDK_BACKEND=x11) because GNOME's Wayland session does not
# let ImageMagick's `import` read other windows. Runs against a throwaway
# demo database, never the user's real data.
#
# Requirements: wmctrl, ImageMagick (import), python3, a running X display.
# Usage: scripts/screenshots.sh [output-dir]
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-"$ROOT/docs/screenshots"}
SANDBOX=${SANDBOX:-/tmp/opencode/ll-shots}
BIN="$ROOT/target/debug/layerbidder"
PAGES=(dashboard import history quotes printers filaments settings)

if command -v magick >/dev/null; then IM=(magick); else IM=(convert); fi

command -v wmctrl >/dev/null || { echo "wmctrl gerekli" >&2; exit 1; }
command -v import >/dev/null || { echo "ImageMagick (import) gerekli" >&2; exit 1; }

# Always rebuild: a stale binary silently shows the wrong page.
(cd "$ROOT" && cargo build -p layerbidder-app)

if pgrep -x layerbidder >/dev/null; then
  echo "LayerBidder zaten çalışıyor; ekran görüntüsü için önce kapatın." >&2
  exit 1
fi

mkdir -p "$OUT"
rm -rf "$SANDBOX"
mkdir -p "$SANDBOX/share" "$SANDBOX/config"

export XDG_DATA_HOME="$SANDBOX/share"
export XDG_CONFIG_HOME="$SANDBOX/config"

# Create the schema, then fill it with demo data.
"$BIN" --db-check >/dev/null
python3 "$ROOT/scripts/seed_demo.py" "$SANDBOX"

shoot() {
  local page=$1 pid wid=""
  GDK_BACKEND=x11 LAYERBIDDER_START_PAGE="$page" "$BIN" >"$SANDBOX/$page.log" 2>&1 &
  pid=$!

  # Match the window by process id: X11 reuses window ids, and the
  # previous instance's window may linger for a moment.
  for _ in $(seq 1 40); do
    wid=$(wmctrl -lp | awk -v pid="$pid" '$3 == pid {print $1; exit}')
    [ -n "$wid" ] && break
    sleep 0.25
  done
  if [ -z "$wid" ]; then
    echo "  hata: $page penceresi açılmadı (log: $SANDBOX/$page.log)" >&2
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    return 1
  fi

  # A compact window keeps the screenshots readable (the adaptive layout
  # clamps the content on very wide windows). The extra 50px account for
  # the invisible CSD shadow margin, trimmed below to an exact 1280x720.
  wmctrl -i -r "$wid" -e 0,0,0,1330,770 2>/dev/null || true
  sleep 1
  import -window "$wid" "$OUT/$page.png"
  "${IM[@]}" "$OUT/$page.png" -fuzz 12% -trim +repage "$OUT/$page.png"

  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  # The X window and the D-Bus name can outlive the process for a moment;
  # the next instance must not activate the dying one.
  for _ in $(seq 1 20); do
    pgrep -x layerbidder >/dev/null || break
    sleep 0.1
  done
  echo "  $OUT/$page.png"
}

echo "Ekran görüntüleri alınıyor:"
for page in "${PAGES[@]}"; do
  shoot "$page"
done

identify "$OUT"/*.png
