[English](../../README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · **한국어** · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

Mac, Windows, Linux PC에서 오프라인으로 PDF를 원하는 크기 이하로 줄입니다.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/04-ready-dark-460x600.png"><img src="../../docs/screens/04-ready-light-520x640.png" width="360" alt="압축 준비 화면"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/13-done-dark-460x600.png"><img src="../../docs/screens/13-done-light-520x640.png" width="360" alt="압축 완료"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Windows의 Pulp, 압축 완료 화면">
</p>

## 기능

- **목표 크기:** 크기를 정하면 그 안에서 가장 좋은 화질을 찾습니다.
- 제한이 없을 때는 **균형**, **최소**, **무손실**.
- 시작하기 전에 예상 크기를 보여 줍니다.
- 원본과 사본을 페이지별로 **비교**합니다.
- 여러 파일을 한 번에 처리합니다.
- Finder와 파일 탐색기, 그리고 .deb를 설치하면 Linux 파일 관리자에 오른쪽 클릭 항목이 있습니다.
- 오프라인으로 작동하며 원본은 절대 바꾸지 않습니다.
- 네트워크 요청은 **업데이트 확인**을 선택할 때뿐이며(Mac에서는 Pulp 메뉴, Windows와 Linux에서는 메뉴 버튼), 사용자, 파일, 컴퓨터에 관한 정보는 보내지 않습니다.

## 압축 결과

Pulp는 각 페이지에 무엇이 있는지 살펴보고 그에 맞게 담습니다. 스캔한 페이지와 그림만 있는 페이지가 가장 많이 줄어듭니다. 선명한 글자, 잉크 색, 배경을 따로, 각각에 맞는 형식으로 저장하기 때문입니다. 무손실은 같은 픽셀을 더 알뜰하게 담을 뿐입니다.

| 문서 | 원본 | 균형 | 최소 | 무손실 |
|---|---:|---:|---:|---:|
| 웹사이트에서 받은 보고서, 모든 페이지가 그림, 71쪽 | 46.4 MB | 3.5 MB | 1.8 MB | 41.8 MB |
| 일반 그림으로 저장된 컬러 스캔, 78쪽 | 44.7 MB | 5.5 MB | 3.2 MB | 35.3 MB |
| 스캐너가 이미 압축한 컬러 스캔, 78쪽 | 4.7 MB | 4.1 MB | 2.8 MB | 4.2 MB |
| 스캐너가 이미 압축한 계약서 스캔, 12쪽 | 508 KB | 431 KB | 292 KB | 455 KB |

Pulp 0.3으로 실제 문서 네 개를 측정한 결과입니다. 문서마다 결과는 다릅니다. 실제 텍스트로 된 PDF는 줄일 것이 거의 없고, 균형과 최소는 보내기 전에 **비교**로 확인하는 것이 좋습니다.

## 설치

### Mac

1. [최신 릴리스](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)에서 `Pulp-0.3.1.dmg`를 내려받습니다.
2. 열어서 Pulp를 '응용 프로그램'으로 드래그합니다.
3. Pulp는 Apple 공증을 받지 않아 처음 실행할 때 macOS가 차단합니다. **시스템 설정 > 개인정보 보호 및 보안**에서 **그래도 열기**를 선택하세요.

macOS 12 이상이 필요하며 Apple Silicon과 Intel을 지원합니다.

### Windows

1. [최신 릴리스](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)에서 `Pulp_0.3.1_x64-setup.exe`를 내려받아 실행합니다.
2. Pulp는 유료 서명 인증서가 없어 Windows에 **Windows의 PC 보호**(Windows protected your PC) 창이 뜹니다. **추가 정보**(More info)를 누른 다음 **실행**(Run anyway)을 누르세요.
3. Pulp는 현재 사용자용으로만 설치되며 관리자 권한이 필요 없습니다.

64비트 Windows 10 또는 11이 필요합니다. Pulp는 Microsoft Edge WebView2를 사용합니다. Windows 11에는 들어 있고, 없으면 설치 프로그램이 추가합니다(이때 한 번은 인터넷이 필요합니다).

왼쪽 위의 메뉴 버튼에 **업데이트 확인…**, **감사의 말**, **Pulp 정보**가 있습니다.

### Linux

[최신 릴리스](https://github.com/mitsuchikun-ctrl/pulp/releases/latest)에서 두 파일 중 하나를 내려받습니다.

- `Pulp_0.3.1_amd64.deb`: Ubuntu 22.04 이상과 Debian 12 이상용. 소프트웨어 설치 프로그램으로 열거나 `sudo apt install ./Pulp_0.3.1_amd64.deb`를 실행합니다.
- `Pulp_0.3.1_amd64.AppImage`: 그 밖의 시스템용. 실행을 허용한 다음(파일 속성 또는 `chmod +x`) 엽니다. FUSE가 없다고 나오면 `libfuse2`를 설치하거나 `--appimage-extract-and-run`을 붙여 실행하세요.

64비트 PC(x86-64)가 필요합니다.

Windows처럼 왼쪽 위에 메뉴 버튼이 있습니다.

Pulp는 Mac, Windows, Linux에서 모두 시스템 언어를 따릅니다. Mac에서 Pulp만 다른 언어로 쓰려면 **시스템 설정 > 일반 > 언어 및 지역 > 응용 프로그램**에서 설정하세요.

## 오른쪽 클릭

Mac에서는 Finder에서 PDF를 오른쪽 클릭하고 **서비스 > Pulp로 압축**을 선택합니다.

Windows에서는 파일 탐색기에서 PDF를 오른쪽 클릭하고 **Pulp로 압축**을 선택합니다(Windows 11에서는 **추가 옵션 표시** 안에 있습니다). 여러 파일을 한 번에 선택할 수 있습니다. 설치해도 기본 PDF 앱은 바뀌지 않습니다.

Linux에서는 .deb가 파일(GNOME), Dolphin, Nemo의 오른쪽 클릭 메뉴에 **Pulp로 압축**을 추가합니다. 파일에는 `python3-nautilus`가 필요하며 apt는 기본적으로 함께 설치합니다. 항목이 아직 보이지 않으면 로그아웃했다가 다시 로그인하거나 파일 관리자를 다시 시작하세요. AppImage는 파일 관리자에 아무것도 추가하지 않습니다. 설치해도 기본 PDF 앱은 바뀌지 않습니다.

## 작동 방식

**무손실**은 모든 페이지의 모양을 그대로 두고, 파일을 더 알뜰하게 담아 용량을 줄입니다. **균형**, **최소**, **목표 크기**는 스캔한 페이지와 그림만 있는 페이지를 층으로 나눠 다시 만듭니다. 선명한 글자, 잉크 색, 부드러운 배경입니다. 글자는 원본의 선명도를 최대 300 dpi까지 유지하며, 다른 방법으로는 제한을 맞출 수 없을 때만 200 또는 150 dpi로 낮추고 이를 알려 줍니다.

## 한계

- 제한이 작으면 도장 아래 글자, 어두운 바탕의 흰 글자, 가는 색 선이 흐려질 수 있습니다. 보내기 전에 비교하세요.
- 읽을 수 있는 가장 작은 사본도 제한을 넘을 수 있습니다.
- 주로 몇 개의 스캔 문서로만 시험했습니다.
- 영어 외의 언어는 기계 번역입니다. 바로잡아 주시면 감사하겠습니다.
- Windows 버전은 GitHub의 Windows Server 2022와 2025 컴퓨터에서 시험했으며, 가정용 PC에서는 아직 시험하지 않았습니다.
- Linux용 .deb와 AppImage는 GitHub의 Ubuntu 컴퓨터에서 시험했습니다(.deb는 22.04와 24.04, AppImage는 24.04). Fedora, Debian 12, Arch에서는 AppImage가 열리고 파일 하나를 압축하는지만 확인했습니다. 가정용 PC에서는 아직 어느 것도 시험하지 않았습니다.

## 소스에서 빌드

Rust(`rust-toolchain.toml`의 버전)와 Node가 필요합니다.

### Mac

Xcode 명령어 라인 도구도 필요합니다.

```sh
npm install         # 의존성 설치
npm run dev         # 앱 실행
npm run build       # .app 빌드
npm test            # 테스트 실행
bash tools/dmg.sh   # 유니버설 DMG (Rust macOS 타깃 두 개 필요)
```

### Windows

Visual Studio 빌드 도구도 필요합니다.

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

Ubuntu에서는 다음 패키지도 필요합니다.

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## 크레딧과 라이선스

- 엔진은 Anomaly의 [Darkline](https://github.com/anomalyco/darkline)(MIT OR Apache-2.0)을 바탕으로 합니다.
- Google의 jpegli(BSD-3-Clause)가 들어 있습니다.
- 그 밖의 타사 코드는 [THIRD_PARTY.md](../../THIRD_PARTY.md)에 있습니다.
- AppImage에는 시스템 라이브러리(WebKitGTK, GTK 등)가 들어 있으며, 각 라이선스는 AppImage 안에 있습니다.

Pulp의 라이선스는 GPL-3.0-or-later입니다. [LICENSE](../../LICENSE)를 참고하세요. 사용, 수정, 공유, 판매할 수 있습니다. 다른 사람에게 전달할 때는 같은 라이선스로 소스 코드를 제공해야 합니다.

0.3.0까지의 버전은 MIT 라이선스로 공개되었습니다.
