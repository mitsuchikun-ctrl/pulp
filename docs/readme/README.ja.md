[English](../../README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · **日本語** · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

PDFを指定サイズ以内に。Mac、Windows、Linuxで、オフラインで。

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/ja/ready-dark.png"><img src="../../docs/screens/ja/ready-light.png" width="360" alt="圧縮の準備ができた状態"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/ja/done-dark.png"><img src="../../docs/screens/ja/done-light.png" width="360" alt="圧縮後"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Windows版Pulpの圧縮後の画面">
</p>

## できること

- **サイズ指定**：上限を決めると、収まる範囲でできるだけ高画質にします。
- 上限がないときは**バランス**、**最小**、**劣化なし**。
- 始める前に仕上がりサイズの目安を表示します。
- 元のファイルとコピーをページごとに**比較**できます。
- 複数ファイルをまとめて処理できます。
- Finder、エクスプローラー、そして.deb版ではLinuxのファイルマネージャーの右クリックメニューから使えます。
- オフラインで動作し、元のファイルは変更しません。
- 通信はアップデートを確認するときだけです（Macでは**Pulp > アップデートを確認…**、WindowsとLinuxではメニューボタンの**更新プログラムの確認…**）。あなた、ファイル、コンピュータに関する情報は送りません。

## 圧縮の例

Pulpは各ページの中身を調べ、それに合った方法でまとめます。特に小さくなるのはスキャンしたページと画像だけのページです。くっきりした文字、インクの色、背景を分けて、それぞれに合った形式で保存するためです。劣化なしは、同じピクセルをより効率よく詰めるだけです。

| 文書 | 元のサイズ | バランス | 最小 | 劣化なし |
|---|---:|---:|---:|---:|
| ウェブサイトのレポート（全ページが画像）、71ページ | 46.4 MB | 3.5 MB | 1.8 MB | 41.8 MB |
| 普通の画像として保存されたカラースキャン、78ページ | 44.7 MB | 5.5 MB | 3.2 MB | 35.3 MB |
| スキャナーで圧縮済みのカラースキャン、78ページ | 4.7 MB | 4.1 MB | 2.8 MB | 4.2 MB |
| スキャナーで圧縮済みの契約書スキャン、12ページ | 508 KB | 431 KB | 292 KB | 455 KB |

Pulp 0.3で実際の文書4点を測定した結果です。結果は文書によって異なります。本物のテキストでできたPDFは、ほとんど小さくなりません。バランスと最小では、送る前に**比較**で確認することをおすすめします。

## インストール

### Mac

1. [最新リリース](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)から`Pulp-0.3.1.dmg`をダウンロードします。
2. 開いて、Pulpを「アプリケーション」にドラッグします。
3. PulpはAppleの公証を受けていないため、初回の起動はmacOSにブロックされます。**システム設定 > プライバシーとセキュリティ**を開き、**このまま開く**を選んでください。

macOS 12以降が必要です。AppleシリコンとIntelに対応しています。

### Windows

1. [最新リリース](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)から`Pulp_0.3.1_x64-setup.exe`をダウンロードして実行します。
2. Pulpは有料の署名証明書を使っていないため、**WindowsによってPCが保護されました**（Windows protected your PC）と表示されます。**詳細情報**（More info）を選び、**実行**（Run anyway）を選んでください。
3. Pulpは現在のユーザーだけにインストールされ、管理者権限は不要です。

64ビット版のWindows 10または11が必要です。PulpはMicrosoft Edge WebView2を使います。Windows 11には入っていて、ない場合はインストーラーが追加します（このとき一度だけインターネット接続が必要です）。

左上のメニューボタンには、**更新プログラムの確認…**、**謝辞**、**Pulpについて**があります。

### Linux

[最新リリース](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)から、次の2つのうちどちらかをダウンロードします。

- `Pulp_0.3.1_amd64.deb`：Ubuntu 22.04以降とDebian 12以降向け。ソフトウェアインストーラーで開くか、`sudo apt install ./Pulp_0.3.1_amd64.deb`を実行します。
- `Pulp_0.3.1_amd64.AppImage`：その他のシステム向け。実行を許可してから（ファイルのプロパティか`chmod +x`）開きます。FUSEがないと表示された場合は、`libfuse2`をインストールするか、`--appimage-extract-and-run`を付けて起動します。

64ビットのPC（x86-64）が必要です。

Windowsと同じく、左上にメニューボタンがあります。

Pulpは、Mac、Windows、Linuxのいずれでもシステムの言語に従います。MacでPulpだけ別の言語にするには、**システム設定 > 一般 > 言語と地域 > アプリケーション**で設定します。

## 右クリック

Mac：FinderでPDFを右クリックして、**サービス > Pulpで圧縮**を選びます。

Windows：エクスプローラーでPDFを右クリックして、**Pulpで圧縮**を選びます（Windows 11では**その他のオプションを確認**（Show more options）の中にあります）。複数のファイルをまとめて選べます。インストールしても、PDFの既定のアプリは変わりません。

Linux：.debをインストールすると、ファイル（GNOME）、Dolphin、Nemoの右クリックメニューに**Pulpで圧縮**が追加されます。ファイルには`python3-nautilus`が必要で、aptは通常これも一緒にインストールします。まだ表示されない場合は、ログアウトしてログインし直すか、ファイルマネージャーを再起動してください。AppImageはファイルマネージャーに何も追加しません。インストールしても、PDFの既定のアプリは変わりません。

## 仕組み

**劣化なし**はどのページも見た目をそのままに、データをより効率よく詰めて小さくします。**バランス**、**最小**、**サイズ指定**は、スキャンしたページや画像だけのページを層に分けて作り直します。くっきりした文字、インクの色、なめらかな背景です。文字は元のくっきりさを保ち（最大300 dpi）、そうしないと上限に収まらないときだけ200または150 dpiに下げ、その場合はPulpが知らせます。

## 限界

- 上限が小さいと、印影の下の文字、濃い地の白文字、細い色の線がぼやけることがあります。送る前に比較してください。
- 読める最小サイズでも上限を超えることがあります。
- テストは主に少数のスキャン文書で行っています。
- 英語以外の言語は機械翻訳です。修正の提案を歓迎します。
- Windows版はGitHubのWindows Server 2022と2025のマシンでテストしましたが、家庭用のPCではまだ試していません。
- Linux版の.debとAppImageは、GitHubのUbuntuマシンでテストしました（.debは22.04と24.04、AppImageは24.04）。Fedora、Debian 12、ArchではAppImageが起動して1つのファイルを圧縮できることだけを確認しました。いずれも家庭用のPCではまだ試していません。

## ソースからビルド

Rust（`rust-toolchain.toml`のバージョン）とNodeが必要です。

### Mac

Xcodeコマンドラインツールも必要です。

```sh
npm install         # 依存関係をインストール
npm run dev         # アプリを実行
npm run build       # .appをビルド
npm test            # テストを実行
bash tools/dmg.sh   # ユニバーサルDMG（RustのmacOSターゲットが両方必要）
```

### Windows

Visual Studioのビルドツールも必要です。

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

Ubuntuでは、次のパッケージも必要です。

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## クレジットとライセンス

- エンジンはAnomalyの[Darkline](https://github.com/anomalyco/darkline)（MIT OR Apache-2.0）をもとにしています。
- Googleのjpegli（BSD-3-Clause）を含みます。
- その他のサードパーティコードは[THIRD_PARTY.md](../../THIRD_PARTY.md)を参照してください。
- AppImageにはシステムライブラリ（WebKitGTK、GTKなど）が含まれます。それぞれのライセンスはAppImageの中にあります。

PulpのライセンスはGPL-3.0-or-laterです。[LICENSE](../../LICENSE)を参照してください。使用、改変、共有、販売ができます。他の人に渡す場合は、同じライセンスでソースコードを提供する必要があります。

0.3.0までのバージョンはMITライセンスで公開されました。
