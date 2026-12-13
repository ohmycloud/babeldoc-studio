#!/bin/sh
set -eu
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_dir"
profile=debug
bundle_engine=false
make_dmg=false
for option in "$@"; do
  case "$option" in
    --release) profile=release ;;
    --bundle-engine) bundle_engine=true ;;
    --dmg) make_dmg=true; bundle_engine=true ;;
    *) printf 'Unknown option: %s\n' "$option" >&2; exit 2 ;;
  esac
done
if [ "$(uname -s)" != Darwin ]; then
  printf '%s\n' 'This packaging script requires macOS.' >&2; exit 1
fi
sh ./scripts/build-provider-icons.sh
if [ "$profile" = release ]; then cargo build --release; else cargo build; fi
./scripts/build-icon.sh
dist_dir=${BABELDOC_DIST_DIR:-$project_dir/dist}
mkdir -p "$dist_dir"
dist_dir=$(CDPATH= cd -- "$dist_dir" && pwd)
bundle="$dist_dir/BabelDOC Studio.app"
export BABELDOC_BUNDLE_DIR="$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp scripts/start-qwen.command "$bundle/Contents/Resources/start-qwen.command"
chmod +x "$bundle/Contents/Resources/start-qwen.command"
cp assets/icon/AppIcon.icns "$bundle/Contents/Resources/AppIcon.icns"
mkdir -p "$bundle/Contents/Resources/licenses/provider-icons"
cp assets/providers/LICENSE-* assets/providers/README.md "$bundle/Contents/Resources/licenses/provider-icons/"
cp "${CARGO_TARGET_DIR:-target}/$profile/nsh-app-babeldoc-studio" "$bundle/Contents/MacOS/BabelDOCStudio"
if [ "$bundle_engine" = true ]; then
  uv sync --project engine --locked --python 3.12
  base_python=$(engine/.venv/bin/python -c 'import sys; print(sys.base_prefix)')
  engine_target="$bundle/Contents/Resources/python"
  rm -rf "$engine_target"
  mkdir -p "$engine_target"
  cp -R "$base_python/." "$engine_target/"
  cp -R engine/.venv/lib/python3.12/site-packages/. "$engine_target/lib/python3.12/site-packages/"
  "$engine_target/bin/python3.12" -I -B -c 'import babeldoc, pymupdf, onnxruntime, lxml.etree; from babeldoc import _rust_il; print("Bundled engine:", babeldoc.__version__)'
  mkdir -p "$bundle/Contents/Resources/licenses"
  engine/.venv/bin/python - <<'PY'
import importlib.metadata
import os
import json
from pathlib import Path
root = Path(os.environ['BABELDOC_BUNDLE_DIR']) / 'Contents/Resources/licenses'
packages = []
for distribution in importlib.metadata.distributions():
    name = distribution.metadata['Name']
    packages.append({'name': name, 'version': distribution.version,
                     'license': distribution.metadata.get('License-Expression') or distribution.metadata.get('License', '')})
    for file in distribution.files or []:
        if any(part.lower() in ('licenses', 'license', 'licence', 'copying', 'notice') or part.lower().startswith(('license.', 'copying.', 'notice.')) for part in file.parts):
            original = distribution.locate_file(file)
            if original.is_file():
                target = root / name / Path(*file.parts)
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(original.read_bytes())
(root / 'python-packages.json').write_text(json.dumps(packages, ensure_ascii=False, indent=2))
PY
  cp engine/uv.lock "$bundle/Contents/Resources/engine-uv.lock"
  cp Cargo.lock "$bundle/Contents/Resources/Cargo.lock"
  cargo metadata --format-version 1 --locked > "$bundle/Contents/Resources/cargo-metadata.json"
  engine/.venv/bin/python - <<'PY'
import json
import os
from pathlib import Path
root = Path(os.environ['BABELDOC_BUNDLE_DIR']) / 'Contents/Resources'
metadata = json.loads((root / 'cargo-metadata.json').read_text())
packages = []
for package in metadata['packages']:
    packages.append({key: package.get(key) for key in ('name', 'version', 'license', 'source')})
    directory = Path(package['manifest_path']).parent
    candidates = [directory, *list(directory.parents)[:2]]
    for candidate in candidates:
        matches = [item for item in candidate.iterdir() if item.is_file() and item.name.upper().startswith(('LICENSE', 'COPYING', 'NOTICE'))]
        if matches:
            for original in matches:
                target = root / 'licenses' / ('rust-' + package['name'] + '-' + package['version']) / original.name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(original.read_bytes())
            break
(root / 'licenses' / 'rust-packages.json').write_text(json.dumps(packages, ensure_ascii=False, indent=2))
(root / 'cargo-metadata.json').unlink()
PY
fi
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>BabelDOCStudio</string>
<key>CFBundleIdentifier</key><string>app.babeldoc.studio</string>
<key>CFBundleName</key><string>BabelDOC Studio</string>
<key>CFBundleDisplayName</key><string>BabelDOC Studio</string>
<key>CFBundleIconFile</key><string>AppIcon.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string>
<key>CFBundleVersion</key><string>18</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
touch "$bundle"
codesign --force --deep --sign - "$bundle"
codesign --verify --deep --strict "$bundle"
printf 'Built: %s\n' "$bundle"
if [ "$make_dmg" = true ]; then
  stage=$(mktemp -d "${TMPDIR:-/tmp}/babeldoc-dmg.XXXXXX")
  trap 'rm -rf "$stage"' EXIT HUP INT TERM
  ditto "$bundle" "$stage/BabelDOC Studio.app"
  ln -s /Applications "$stage/Applications"
  hdiutil create -volname 'BabelDOC Studio' -srcfolder "$stage" -ov -format UDZO "$dist_dir/BabelDOC-Studio-0.2.0.dmg"
  (
    cd "$dist_dir"
    shasum -a 256 BabelDOC-Studio-0.2.0.dmg > BabelDOC-Studio-0.2.0.dmg.sha256
  )
fi
