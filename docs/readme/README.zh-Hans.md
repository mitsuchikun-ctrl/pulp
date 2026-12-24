[English](../../README.md) · **简体中文** · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

在 Mac、Windows 或 Linux 电脑上离线把 PDF 压到指定大小以内。

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/zh-Hans/ready-dark.png"><img src="../../docs/screens/zh-Hans/ready-light.png" width="360" alt="准备压缩"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/zh-Hans/done-dark.png"><img src="../../docs/screens/zh-Hans/done-light.png" width="360" alt="压缩完成"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Windows 上的 Pulp，已压缩完成">
</p>

## 功能

- **目标大小**：给定上限，Pulp 会在上限之内找最好的画质。
- 没有上限要求时，可选**均衡**、**最小**或**无损**。
- 开始前就能看到预计大小。
- **对比**原文件与副本，逐页查看。
- 一次处理多个文件。
- 访达和文件资源管理器的右键菜单项；用 .deb 安装时，Linux 文件管理器里也有。
- 完全离线工作，从不改动原文件。
- 唯一的联网请求是**检查更新**，仅在你选择时发出（Mac 上在 Pulp 菜单里，Windows 和 Linux 上在菜单按钮里），不发送任何关于你、你的文件或电脑的信息。

## 实测结果

Pulp 会先分析每一页的内容，再按内容打包。扫描页和纯图片页缩小得最多，因为清晰的文字、墨色和背景分开存储，各用适合自己的方式。无损只是把同样的像素打包得更紧凑。

| 文档 | 原始 | 均衡 | 最小 | 无损 |
|---|---:|---:|---:|---:|
| 网站下载的报告，每页都是图片，71 页 | 46.4 MB | 3.5 MB | 1.8 MB | 41.8 MB |
| 以普通图片保存的彩色扫描件，78 页 | 44.7 MB | 5.5 MB | 3.2 MB | 35.3 MB |
| 扫描仪已压缩过的彩色扫描件，78 页 | 4.7 MB | 4.1 MB | 2.8 MB | 4.2 MB |
| 扫描仪已压缩过的合同扫描件，12 页 | 508 KB | 431 KB | 292 KB | 455 KB |

以上是用 Pulp 0.3 对四份真实文档测得的结果。你的文件会有所不同：由真正文字构成的 PDF 可压缩的空间很小；使用均衡和最小时，发送前最好打开**对比**看一下。

## 安装

### Mac

1. 从[最新发布页](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)下载 `Pulp-0.3.1.dmg`。
2. 打开后将 Pulp 拖到“应用程序”。
3. Pulp 未经 Apple 公证，首次打开会被 macOS 拦截。请打开**系统设置 > 隐私与安全性**，点按**仍要打开**。

需要 macOS 12 或更高版本，支持 Apple 芯片和 Intel。

### Windows

1. 从[最新发布页](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)下载 `Pulp_0.3.1_x64-setup.exe` 并运行。
2. Pulp 没有付费的签名证书，所以 Windows 会提示 **Windows 已保护你的电脑**。点**更多信息**，再点**仍要运行**。
3. Pulp 只为当前用户安装，不需要管理员权限。

需要 64 位的 Windows 10 或 11。Pulp 使用 Microsoft Edge WebView2：Windows 11 自带，如果缺少，安装程序会自动添加（仅这一次需要联网）。

左上角的菜单按钮里有**检查更新…**、**致谢**和**关于 Pulp**。

### Linux

从[最新发布页](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)下载以下两个文件中的一个：

- `Pulp_0.3.1_amd64.deb`：适用于 Ubuntu 22.04 或更高版本、Debian 12 或更高版本。用软件安装器打开，或运行 `sudo apt install ./Pulp_0.3.1_amd64.deb`。
- `Pulp_0.3.1_amd64.AppImage`：适用于其他系统。先允许它运行（在文件属性里设置，或用 `chmod +x`），再打开。如果提示缺少 FUSE，请安装 `libfuse2`，或加上 `--appimage-extract-and-run` 启动。

需要 64 位电脑（x86-64）。

和 Windows 上一样，左上角有一个菜单按钮。

在 Mac、Windows 和 Linux 上，Pulp 都跟随系统语言。在 Mac 上如只想让 Pulp 使用其他语言，请前往**系统设置 > 通用 > 语言与地区 > 应用程序**。

## 右键菜单

Mac：在访达中右键点按 PDF，选取**服务 > 用 Pulp 压缩**。

Windows：在文件资源管理器中右键点击 PDF，选择**用 Pulp 压缩**（Windows 11 上在**显示更多选项**里）。可以一次选中多个文件。安装 Pulp 不会更改默认的 PDF 应用。

Linux：.deb 会在“文件”（GNOME）、Dolphin 和 Nemo 的右键菜单里加入**用 Pulp 压缩**。“文件”需要 `python3-nautilus`，apt 默认会一并安装。如果还没有出现，请注销后重新登录，或重启文件管理器。AppImage 不会在文件管理器里添加任何内容。安装 Pulp 不会更改默认的 PDF 应用。

## 工作原理

**无损**让每一页看起来完全一样，靠更紧凑地打包来节省空间。**均衡**、**最小**和**目标大小**会把扫描页和纯图片页分层重建：清晰的文字、墨色和柔和的背景。文字保持原件的清晰度（最高 300 dpi），只有在无法以其他方式达到上限时才降到 200 或 150 dpi，并且 Pulp 会告诉你。

## 局限

- 上限很小时，印章下的文字、深底白字和彩色细线可能变模糊。发送前请先对比。
- 可读的最小副本仍可能超过上限。
- 主要只在少量扫描件上测试过。
- 英文以外的语言由机器翻译，欢迎指正。
- Windows 版在 GitHub 的 Windows Server 2022 和 2025 机器上测试过，还没有在家用电脑上测试。
- Linux 版的 .deb 和 AppImage 在 GitHub 的 Ubuntu 机器上测试过（.deb 用 22.04 和 24.04，AppImage 用 24.04）。在 Fedora、Debian 12 和 Arch 上，AppImage 只检查了能否打开并压缩一个文件。这些都还没有在家用电脑上测试。

## 从源代码构建

需要 Rust（版本见 `rust-toolchain.toml`）和 Node。

### Mac

还需要 Xcode 命令行工具。

```sh
npm install         # 安装依赖
npm run dev         # 运行应用
npm run build       # 构建 .app
npm test            # 运行测试
bash tools/dmg.sh   # 通用架构 DMG（需要两个 Rust macOS 目标）
```

### Windows

还需要 Visual Studio 生成工具。

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

在 Ubuntu 上还需要这些软件包。

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## 致谢与许可

- 压缩引擎基于 Anomaly 的 [Darkline](https://github.com/anomalyco/darkline)（MIT OR Apache-2.0）。
- 包含 Google 的 jpegli（BSD-3-Clause）。
- 其他第三方代码见 [THIRD_PARTY.md](../../THIRD_PARTY.md)。
- AppImage 内带有系统库（WebKitGTK、GTK 等），各自适用其许可证，许可证就在 AppImage 里。

Pulp 采用 GPL-3.0-or-later 许可证：见 [LICENSE](../../LICENSE)。你可以使用、修改、分享和出售它；任何人把它传给别人时，必须按同一许可证提供源代码。

0.3.0 及更早的版本是按 MIT 许可证发布的。
