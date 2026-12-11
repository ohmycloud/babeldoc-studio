# BabelDOC Studio 应用图标

来源：用户提供的 `animal-shelter.svg`，原件保存在 `animal-shelter-original.svg`。

- 猫咪：暖橘色 `#D87945`。
- 应用底板：奶油白 `#FFF5E8`；底板外透明。
- `animal-shelter-colored.svg`：透明背景的上色版本，保留原始 path 与 viewBox。
- `AppIcon.svg`：macOS 应用图标矢量源文件，增加留白和圆角底板；猫咪 path 未改动。
- `AppIcon.png`、`AppIcon.iconset/`、`AppIcon.icns`：由矢量源文件直接导出的应用资源。

使用 SVG 直接配色，无 AI 重绘。`scripts/build-icon.sh` 使用 librsvg 的 `rsvg-convert` 按每个目标尺寸渲染，再通过 macOS `iconutil` 打包 ICNS。需要安装渲染器时使用 `brew install librsvg`。

原书本图标画稿与生成记录保存在 `archive/`，不参与构建。
