[English](../../README.md) · [简体中文](README.zh-Hans.md) · **繁體中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

在 Mac、Windows 或 Linux 電腦上離線把 PDF 壓到指定大小以內。

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/04-ready-dark-460x600.png"><img src="../../docs/screens/04-ready-light-520x640.png" width="360" alt="準備壓縮"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/13-done-dark-460x600.png"><img src="../../docs/screens/13-done-light-520x640.png" width="360" alt="壓縮完成"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Windows 上的 Pulp，已壓縮完成">
</p>

## 功能

- **目標大小**：指定上限，Pulp 會在上限之內找出最好的畫質。
- 沒有上限要求時，可選**均衡**、**最小**或**無損**。
- 開始前就能看到預估大小。
- **比較**原始檔案與副本，逐頁檢視。
- 一次處理多個檔案。
- Finder 與檔案總管的右鍵選單項目；用 .deb 安裝時，Linux 的檔案管理員裡也有。
- 完全離線運作，絕不更動原始檔案。
- 唯一的網路要求是檢查更新，只在你選擇時送出（Mac 上是 **Pulp > 檢查更新項目…**，Windows 和 Linux 上是選單按鈕裡的**檢查更新…**），不傳送任何關於你、你的檔案或電腦的資訊。

## 實測結果

Pulp 會先分析每一頁的內容，再依內容封裝。掃描頁和純圖片頁縮小得最多，因為清晰的文字、墨色與背景分開儲存，各用適合自己的方式。無損只是把同樣的像素封裝得更緊密。

| 文件 | 原始 | 均衡 | 最小 | 無損 |
|---|---:|---:|---:|---:|
| 網站下載的報告，每頁都是圖片，71 頁 | 46.4 MB | 3.5 MB | 1.8 MB | 41.8 MB |
| 以一般圖片儲存的彩色掃描檔，78 頁 | 44.7 MB | 5.5 MB | 3.2 MB | 35.3 MB |
| 掃描器已壓縮過的彩色掃描檔，78 頁 | 4.7 MB | 4.1 MB | 2.8 MB | 4.2 MB |
| 掃描器已壓縮過的合約掃描檔，12 頁 | 508 KB | 431 KB | 292 KB | 455 KB |

以上是用 Pulp 0.3 對四份真實文件測得的結果。你的檔案會有所不同：由真正文字構成的 PDF 可壓縮的空間很小；使用均衡和最小時，傳送前最好打開**比較**看一下。

## 安裝

### Mac

1. 從[最新版本頁面](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)下載 `Pulp-0.3.1.dmg`。
2. 打開後將 Pulp 拖到「應用程式」。
3. Pulp 未經 Apple 公證，第一次打開會被 macOS 阻擋。請打開**系統設定 > 隱私權與安全性**，按一下**強制打開**。

需要 macOS 12 或以上版本，支援 Apple 晶片與 Intel。

### Windows

1. 從[最新版本頁面](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)下載 `Pulp_0.3.1_x64-setup.exe` 並執行。
2. Pulp 沒有付費的簽署憑證，所以 Windows 會顯示 **Windows 已保護您的電腦**（Windows protected your PC）。按一下**其他資訊**（More info），再按**仍要執行**（Run anyway）。
3. Pulp 只為目前的使用者安裝，不需要系統管理員權限。

需要 64 位元的 Windows 10 或 11。Pulp 使用 Microsoft Edge WebView2：Windows 11 已內建，如果缺少，安裝程式會自動加入（只有這次需要連網）。

左上角的選單按鈕裡有**檢查更新…**、**致謝**和**關於 Pulp**。

### Linux

從[最新版本頁面](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)下載以下兩個檔案中的一個：

- `Pulp_0.3.1_amd64.deb`：適用於 Ubuntu 22.04 或以上版本、Debian 12 或以上版本。用軟體安裝程式打開，或執行 `sudo apt install ./Pulp_0.3.1_amd64.deb`。
- `Pulp_0.3.1_amd64.AppImage`：適用於其他系統。先允許它執行（在檔案屬性裡設定，或用 `chmod +x`），再打開。如果顯示缺少 FUSE，請安裝 `libfuse2`，或加上 `--appimage-extract-and-run` 啟動。

需要 64 位元電腦（x86-64）。

和 Windows 上一樣，左上角有一個選單按鈕。

在 Mac、Windows 和 Linux 上，Pulp 都跟隨系統語言。在 Mac 上如只想讓 Pulp 使用其他語言，請前往**系統設定 > 一般 > 語言與地區 > 應用程式**。

## 右鍵選單

Mac：在 Finder 中按右鍵點選 PDF，選擇**服務 > 用 Pulp 壓縮**。

Windows：在檔案總管中按右鍵點選 PDF，選擇**用 Pulp 壓縮**（Windows 11 上在**顯示其他選項**（Show more options）裡）。可以一次選取多個檔案。安裝 Pulp 不會更改預設的 PDF 應用程式。

Linux：.deb 會在「檔案」（GNOME）、Dolphin 和 Nemo 的右鍵選單裡加入**用 Pulp 壓縮**。「檔案」需要 `python3-nautilus`，apt 預設會一併安裝。如果還沒有出現，請登出後重新登入，或重新啟動檔案管理員。AppImage 不會在檔案管理員裡加入任何項目。安裝 Pulp 不會更改預設的 PDF 應用程式。

## 運作方式

**無損**讓每一頁看起來完全一樣，靠更緊密地封裝來節省空間。**均衡**、**最小**和**目標大小**會把掃描頁和純圖片頁分層重建：清晰的文字、墨色與柔和的背景。文字維持原檔的清晰度（最高 300 dpi），只有在無法以其他方式達到上限時才降到 200 或 150 dpi，而且 Pulp 會告訴你。

## 限制

- 上限很小時，印章下的文字、深底白字與彩色細線可能變模糊。傳送前請先比較。
- 可閱讀的最小副本仍可能超過上限。
- 主要只在少數掃描檔上測試過。
- 英文以外的語言由機器翻譯，歡迎指正。
- Windows 版在 GitHub 的 Windows Server 2022 和 2025 機器上測試過，尚未在家用電腦上測試。
- Linux 版的 .deb 和 AppImage 在 GitHub 的 Ubuntu 機器上測試過（.deb 用 22.04 和 24.04，AppImage 用 24.04）。在 Fedora、Debian 12 和 Arch 上，AppImage 只檢查了能否打開並壓縮一個檔案。這些都尚未在家用電腦上測試。

## 從原始碼建置

需要 Rust（版本見 `rust-toolchain.toml`）與 Node。

### Mac

另需 Xcode 命令列工具。

```sh
npm install         # 安裝相依套件
npm run dev         # 執行 app
npm run build       # 建置 .app
npm test            # 執行測試
bash tools/dmg.sh   # 通用版 DMG（需要兩個 Rust macOS 目標）
```

### Windows

另需 Visual Studio 建置工具。

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

在 Ubuntu 上還需要這些套件。

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## 致謝與授權

- 壓縮引擎以 Anomaly 的 [Darkline](https://github.com/anomalyco/darkline) 為基礎（MIT OR Apache-2.0）。
- 包含 Google 的 jpegli（BSD-3-Clause）。
- 其他第三方程式碼見 [THIRD_PARTY.md](../../THIRD_PARTY.md)。
- AppImage 內帶有系統函式庫（WebKitGTK、GTK 等），各自適用其授權條款，條款就在 AppImage 裡。

Pulp 採用 GPL-3.0-or-later 授權：見 [LICENSE](../../LICENSE)。你可以使用、修改、分享和販售它；任何人把它傳給別人時，必須依同一授權提供原始碼。

0.3.0 及更早的版本是以 MIT 授權發佈的。
