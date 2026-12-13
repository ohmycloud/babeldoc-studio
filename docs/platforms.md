# 多端构建与运行

依赖采用 crates.io 的 NSH 最新正式版 v0.9.0，由 Cargo.lock 锁定，CLI 同样使用 0.9.0。桌面本地工作空间保留 Rust/Python 分进程架构；`clients/nsh.json` 使用共享 Rust `RemoteApp`，服务端继续复用相同 Python 翻译桥接代码，支持 PDF、DOCX、EPUB。

## 翻译服务

在已配置引擎的 Mac / Linux / Windows 电脑启动：

```sh
export BABELDOC_SERVER_TOKEN='替换为随机生成且至少24字符的令牌'
engine/.venv/bin/python engine/server.py --host 127.0.0.1 --port 8787 --origin http://localhost:8080
```

服务默认仅监听回环地址。手机需要访问电脑时自行选择监听地址；跨设备部署使用 HTTPS 反向代理，并精确指定 Web 页面的 `--origin`（可重复）。不要把开发用 HTTP 接口直接公开到互联网。HTTPS 网页不能访问 HTTP 后端；iOS 与 Android 正式包使用 HTTPS 服务。

客户端填写翻译服务 URL 和令牌，再选择模型服务、模型名称、API Key。千问与 Ollama 的 `localhost` 地址从服务端解析，不指向手机。模型 Key 仅保留在客户端内存并按任务发送给服务端，不写入任务记录。服务是单用户单任务服务，最大上传 100 MB；任务期间持续运行服务。文档与译文保存在服务端 `output/gateway`，不会自动清理，按需自行保留或删除。

## 共享客户端

```sh
nsh run clients --target web
nsh run clients --target ios
nsh run clients --target android
nsh run clients --target linux
nsh package clients --target web --out dist/web
nsh package clients --target ios-simulator --out dist/ios-simulator
nsh package clients --target android --out dist/android
nsh package clients --target linux --out dist/linux
```

Web 静态包可在本机运行 `python3 -m http.server 8080 --directory "dist/web/BabelDOC Studio"` 后访问 `http://localhost:8080`。使用 `nsh run` 开发服务器时，将翻译服务的 `--origin` 改成终端实际显示的网页来源。

上传、模型 API 配置、页码、目标语言、自动术语开关、进度、取消、下载共用 Rust 组件。当前远程客户端尚未提供桌面完整的批量队列、CSV 导入、预览和高级排版设置；不能把这些功能视为已对齐。上传文档阶段暂不支持取消；翻译任务建立后可取消。手机后台挂起时界面轮询可能停止，服务端任务仍继续；客户端不保存重连任务历史，页面关闭前请保持连接。

交叉编译时使用 rustup 管理的编译器和目标标准库；如果系统另装了 Homebrew Rust，可在命令前指定 `RUSTC="$(rustup which rustc)" RUSTDOC="$(rustup which rustdoc)"`。macOS 构建 Web 时还需安装 LLVM，并将其 `bin` 目录加入 PATH，供 zstd C 代码调用 `llvm-ar`。Web 打包还需 `wasm-bindgen-cli 0.2.130`，必须与 Cargo.lock 中的 wasm-bindgen 版本匹配；可运行 `cargo install wasm-bindgen-cli --version 0.2.130 --locked`。

iOS 需要 Xcode 和目标 SDK；上架/真机 IPA 需要用户自己的开发者签名与 provisioning profile。Android 需要可在构建机运行的 JDK、API 35 SDK、Build Tools 35.0.0、NDK（本次使用 28.2.13676358）；Apple Silicon 上应选择 ARM 版 JDK；正式发布需用户自己的 keystore。Linux 需要 GTK 4.14+ 和 Pango；不能仅在 macOS 上完成 GTK 运行验证。Web 通过浏览器选择文件；移动端调用系统文件选择器。结果使用有效期两分钟且一次性的下载链接，在浏览器中下载。

`.github/workflows/platforms.yml` 提供各系统构建检查与客户端产物；只有实际 CI 运行通过后才能视为对应平台构建通过。工作流创建不等于已经验证。

## 本次验证范围

- macOS：NSH 0.9.0 桌面构建、30 项 Rust 测试、Clippy、文档检查及 build 18 的签名 / DMG 完整性校验通过。
- Web：WASM 编译及全部目标 Clippy 检查通过；在 390 px 窄屏检查服务商下拉向下展开；通过浏览器选择文件、上传、调用真实翻译桥接、下载 DOCX，并确认译文内容。模型使用本地固定响应测试服务，此验证不评估大模型翻译质量。
- iOS：已生成模拟器 .app，在 iPhone 17 / iOS 27.0 模拟器安装启动并检查原生界面；尚未验证真机和 App Store 分发。
- Android：已生成 ARM64 调试签名 APK，v2 / v3 签名、包名、API 35 及 ABI 检查通过，尚未连接 Android 真机做交互验证；不作为商店发布签名包。
- Python 服务：36 项测试中 31 项通过、5 项可选集成测试跳过，含令牌、跨域、上传、任务、取消、下载票据测试。
- Linux：本机交叉检查因缺少 Linux GTK / pkg-config sysroot 未完成；尝试启动现有 Docker Desktop 后后端退出，仍无可用 Linux 运行环境。已提供 Ubuntu 24.04 CI 配置，尚未运行 CI 或验证 Linux 图形界面。
