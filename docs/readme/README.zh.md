<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**为电脑播放的声音提供实时字幕与翻译。完全离线。**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Platform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#平台支持)
[![Version](https://img.shields.io/badge/version-0.2.1-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
**中文** ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="Marswind 窗口：左侧为原文，右侧为西班牙语译文" width="900">

</div>

Marswind 识别电脑播放的语音，并实时显示字幕和译文。你可以收听所有系统音频，
也可以选择单个应用，例如正在播放视频或进行通话的浏览器。macOS 上使用 Core Audio
捕获音频。

模型下载后，语音识别和翻译均在本机运行。

## 功能

- 随着讲话逐步补充字幕，并分段显示已确认内容的译文。
- 下载模型时校验 SHA-256。模型目录包含 6 个识别模型、4 个翻译模型，以及用于检测语音片段的 Silero。
- 在「历史」中保存转录记录，可以导出为文本、字幕（`.srt`）或带时间戳的 JSON。
- 提供 4 段示例音频，支持浅色和深色主题，也可以调整界面缩放。

### 语言

界面和翻译支持英语、俄语、德语、西班牙语、法语、意大利语、葡萄牙语、
波兰语、土耳其语、乌克兰语、中文、日语和韩语。首次启动时，界面语言和翻译目标语言
按系统语言设置选择。没有匹配项时使用英语。默认自动识别说话者使用的语言，支持
Whisper 可识别的所有语言。

## 工作原理

```
系统音频 → 16 kHz 单声道 → 语音活动检测（Silero）
         → 语音识别（whisper.cpp） → 翻译（llama.cpp） → 字幕
```

翻译在独立进程中运行。模型加载期间，音频暂存在内存中，语音识别启动后再处理。
Whisper 可以复用自动检测语言时的编码结果。在 Apple Silicon 的标准构建中，
Large v3 Turbo 模型处理英语语音时使用较短的上下文。在 Apple Silicon 上，当音频
窗口延长时，Silero 会复用窗口起始处未变化的那部分音频所对应的状态。
[架构](../ARCHITECTURE.md) · [性能测量](../PERFORMANCE.md)

## 平台支持

搭载 Apple Silicon 或 Intel 处理器、运行 macOS 14.4 及以上版本的 Mac 可以捕获
系统音频。Windows 和 Linux 目前尚不支持音频捕获。

## 系统要求

| | |
|---|---|
| 内存 | 语音识别建议使用 8 GB，同时使用翻译建议使用 16 GB |
| 磁盘空间 | 一个识别模型、Silero 和一个可选的翻译模型约需 80 MB 至 6.7 GB |

## 安装

### 下载

从[最新版本](https://github.com/glenau/marswind/releases/latest)下载对应的磁盘映像。
Apple Silicon 选择以 `arm64.dmg` 结尾的文件，Intel 选择以 `x86_64.dmg` 结尾的文件。
打开映像，将 Marswind 拖入「应用程序」文件夹。

应用使用 ad hoc 签名。如果 Gatekeeper 阻止首次启动，请先核对下载文件的校验和。
然后打开**系统设置 → 隐私与安全性**，在**安全性**区域找到 Marswind，选择**仍要打开**
并确认。

### 从源代码构建

安装 Xcode 命令行工具（`xcode-select --install`）、稳定版 [Rust](https://rustup.rs)、
[Node.js](https://nodejs.org) 20 或更高版本（含 npm）以及 [CMake](https://cmake.org)。

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

脚本会按锁定版本安装依赖，构建并签名应用和翻译组件，再将应用复制到
`/Applications/Marswind.app`。如果只为当前用户安装，请运行
`bash scripts/install-macos.sh "$HOME/Applications"`。

### 首次运行

1. 打开 Marswind。在**设置 → 模型**中安装一个识别模型，Silero 会一同安装。要显示译文，请安装一个翻译模型。
2. 内存至少为 16 GB 的 Mac 推荐使用 `Large v3 Turbo (compressed)` 和 `Qwen3 4B Instruct`（合计约 3.1 GB）。内存至少为 8 GB 且低于 16 GB 的 Mac 推荐使用 `Small` 和 `Qwen3 1.7B`（合计约 1.8 GB）。
3. **自动选择**优先使用已安装的推荐模型。推荐模型未安装时，使用列表中该类型的首个已安装模型。你也可以在**设置 → 常规**中手动选择已安装的模型，包括轻量翻译模型 Hy-MT3 1.8B。未安装翻译模型时会显示原文字幕。[模型和许可证](../MODELS.md)
4. 点击**开始收听**，在 macOS 提示时允许录制系统音频，然后播放含有语音的音频，或在设置中播放一段示例音频。[音频录制权限说明](https://support.apple.com/guide/mac-help/mchld6aa7d23/mac)

### 更新

打开**设置 → 关于 → 检查更新**。如果有新版本，点击**下载**。应用会将适用于
本机架构的磁盘映像保存到「下载」，核对 SHA-256 后在访达中显示文件。打开映像，
替换「应用程序」中的旧版。

若要更新从源代码构建的版本，请先退出应用，更新本地仓库，再使用同一安装位置重新
运行安装脚本。重新构建后，macOS 可能会再次请求系统音频录制权限。

## 开发

```bash
npm run dev:macos
npm run check
npm run build:dmg
```

`dev:macos` 构建、签名并启动调试版应用。`check` 检查 Svelte 和 TypeScript。
`build:dmg` 在 Cargo 构建目录（默认为 `src-tauri/target`）中生成
已签名的应用磁盘映像及其校验和文件。
[开发和构建](../../CONTRIBUTING.md) · [发布流程](../RELEASING.md) · [在 Apple Silicon 上构建 Core ML 编码器支持](../MODELS.md#optional-core-ml-encoder-on-apple-silicon)

## 测试

在刚克隆的仓库中运行 Rust 测试前，先构建翻译组件。

```bash
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

检查捕获、识别和翻译的脚本需要已签名的应用和已安装的模型。测试音频通过系统输出播放。
[测试命令和测量方法](../../tests/README.md)

## 隐私

音频在内存中处理。转录记录保存在本机，可从「历史」中删除。应用只在用户下载模型、
检查更新或下载更新时联网。应用无需账号，也不收集遥测数据。

## 参与贡献

[贡献指南](../../CONTRIBUTING.md) · [行为准则](../../CODE_OF_CONDUCT.md) · [报告安全漏洞](../../SECURITY.md)

## 许可证

Marswind 的代码采用 [MIT](../../LICENSE) 许可证。Whisper 和 Silero 采用 MIT，
Qwen3 和 Hy-MT3 采用 Apache-2.0。下载模型前，可以在应用中查看其许可证。
[模型许可证](../MODELS.md#licenses) · [依赖项许可证](../../THIRD-PARTY-NOTICES.md)
