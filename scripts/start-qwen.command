#!/bin/sh
set -eu
# Only use already-downloaded weights. Never silently download a different model.
model_dir=${BABELDOC_QWEN_MODEL:-}
if [ -z "$model_dir" ]; then
  cache=${HF_HUB_CACHE:-${HF_HOME:-$HOME/.cache/huggingface}/hub}
  repo="$cache/models--shinmegamiboson--Qwen4-35B-A3B-LookAtMyQuant-14.7GB"
  if [ -f "$repo/refs/main" ]; then
    revision=$(cat "$repo/refs/main")
    model_dir="$repo/snapshots/$revision"
  fi
fi
if [ -z "$model_dir" ] || [ ! -f "$model_dir/manifest.json" ]; then
  printf '%s\n' '未找到已下载的 Qwen4 14.7GB 模型。请设置 BABELDOC_QWEN_MODEL 为本地模型目录。' >&2
  exit 1
fi
lamq_bin=${LAMQ_BIN:-$HOME/.local/bin/lamq}
if [ ! -x "$lamq_bin" ]; then
  lamq_bin=$(command -v lamq || true)
fi
if [ -z "$lamq_bin" ]; then
  printf '%s\n' '未找到 lamq。请先按模型仓库的说明安装 LookAtMyQuant 运行时。' >&2
  exit 1
fi
printf '%s\n' '正在加载本地千问模型。看到 loaded 后，在应用中读取模型列表或测试翻译。' '服务地址：http://127.0.0.1:8088/v1；按 Ctrl+C 停止服务。'
exec env HF_HUB_OFFLINE=1 "$lamq_bin" serve "$model_dir" \
  --host 127.0.0.1 --port 8088 --model-id qwen4-35b-a3b-lamq \
  --context 8192 --max-tokens 2048 --reasoning-effort none --temp 0 --max-batch 1
