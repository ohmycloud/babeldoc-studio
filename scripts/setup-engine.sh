#!/bin/sh
set -eu
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
uv sync --project "$project_dir/engine" --python 3.12
printf '%s\n' '翻译引擎安装完成。打开应用，点击「检查引擎」。'
