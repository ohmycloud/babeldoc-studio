#!/bin/sh
set -eu
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
for icon in "$project_dir"/assets/providers/*.svg; do
  rsvg-convert --width 72 --height 72 --stylesheet "$project_dir/assets/providers/foreground.css" "$icon" --output "${icon%.svg}.png"
  { printf 'data:image/png;base64,'; base64 < "${icon%.svg}.png" | tr -d '\n'; } > "${icon%.svg}.uri"
done
