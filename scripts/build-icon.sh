#!/bin/sh
set -eu
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
artwork="$project_dir/assets/icon"
iconset="$artwork/AppIcon.iconset"
mkdir -p "$iconset"
if ! command -v rsvg-convert >/dev/null 2>&1; then
  printf '%s\n' 'Install the SVG renderer first: brew install librsvg' >&2
  exit 1
fi
rsvg-convert --width 1024 --height 1024 "$artwork/AppIcon.svg" --output "$artwork/AppIcon.png"
for size in 16 32 128 256 512; do
  double=$((size * 2))
  rsvg-convert --width "$size" --height "$size" "$artwork/AppIcon.svg" --output "$iconset/icon_${size}x${size}.png"
  rsvg-convert --width "$double" --height "$double" "$artwork/AppIcon.svg" --output "$iconset/icon_${size}x${size}@2x.png"
done
iconutil --convert icns "$iconset" --output "$artwork/AppIcon.icns"
printf 'Built: %s\n' "$artwork/AppIcon.icns"
