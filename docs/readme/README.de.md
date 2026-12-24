[English](../../README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · **Deutsch** · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

Bringt ein PDF unter eine Größengrenze, auf deinem Mac, Windows- oder Linux-Rechner und offline.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/04-ready-dark-460x600.png"><img src="../../docs/screens/04-ready-light-520x640.png" width="360" alt="Bereit zum Komprimieren"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/13-done-dark-460x600.png"><img src="../../docs/screens/13-done-light-520x640.png" width="360" alt="Fertige Kopie"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Pulp unter Windows mit fertiger Kopie">
</p>

## Funktionen

- **Zielgröße:** Du nennst eine Grenze, Pulp sucht die beste Qualität, die darunter passt.
- **Ausgewogen**, **Minimal** und **Verlustfrei**, wenn es keine Grenze gibt.
- Eine Schätzung des Ergebnisses vor dem Start.
- Original und Kopie Seite für Seite **vergleichen**.
- Mehrere Dateien auf einmal.
- Ein Eintrag im Kontextmenü von Finder, Explorer und, mit dem .deb, Linux-Dateiverwaltungen.
- Arbeitet offline und ändert nie das Original.
- Die einzige Netzwerkanfrage ist **Nach Updates suchen**, nur wenn du sie wählst (auf dem Mac im Menü „Pulp“, unter Windows und Linux über den Menüknopf); sie sendet nichts über dich, deine Dateien oder deinen Computer.

## Ergebnisse

Pulp misst, was jede Seite enthält, und packt sie entsprechend. Gescannte Seiten und reine Bildseiten schrumpfen am stärksten, weil scharfer Text, Tintenfarben und Hintergrund getrennt gespeichert werden, jeweils in der passenden Form. Verlustfrei packt nur dieselben Pixel besser.

| Dokument | Original | Ausgewogen | Minimal | Verlustfrei |
|---|---:|---:|---:|---:|
| Bericht von einer Website, jede Seite ein Bild, 71 Seiten | 46,4 MB | 3,5 MB | 1,8 MB | 41,8 MB |
| Farbscan, als einfache Bilder gespeichert, 78 Seiten | 44,7 MB | 5,5 MB | 3,2 MB | 35,3 MB |
| Farbscan, vom Scanner bereits komprimiert, 78 Seiten | 4,7 MB | 4,1 MB | 2,8 MB | 4,2 MB |
| Vertragsscan, vom Scanner bereits komprimiert, 12 Seiten | 508 KB | 431 KB | 292 KB | 455 KB |

Gemessen mit Pulp 0.3 an vier echten Dokumenten. Bei deinen sieht es anders aus: Ein PDF aus echtem Text hat wenig einzusparen, und bei Ausgewogen und Minimal lohnt sich vor dem Senden ein Blick in **Vergleichen**.

## Installation

### Mac

1. Lade `Pulp-0.3.1.dmg` aus [der neuesten Version](https://github.com/mitsuchikun-ctrl/pulp/releases/latest).
2. Öffne es und ziehe Pulp in den Ordner „Programme“.
3. Pulp ist nicht von Apple notarisiert, deshalb blockiert macOS den ersten Start. Öffne **Systemeinstellungen > Datenschutz & Sicherheit** und wähle **Dennoch öffnen**.

Benötigt macOS 12 oder neuer, mit Apple Chip oder Intel.

### Windows

1. Lade `Pulp_0.3.1_x64-setup.exe` aus [der neuesten Version](https://github.com/mitsuchikun-ctrl/pulp/releases/latest) und starte die Datei.
2. Pulp hat kein bezahltes Signaturzertifikat, deshalb meldet Windows **Der Computer wurde durch Windows geschützt**. Wähle **Weitere Informationen** und dann **Trotzdem ausführen**.
3. Pulp wird nur für dein Benutzerkonto installiert und braucht keine Administratorrechte.

Benötigt Windows 10 oder 11 mit 64 Bit. Pulp nutzt Microsoft Edge WebView2: Windows 11 hat es, und falls es fehlt, ergänzt es das Installationsprogramm (dafür ist einmal Internet nötig).

Der Menüknopf oben links enthält **Nach Updates suchen …**, **Danksagungen** und **Über Pulp**.

### Linux

Lade eine von zwei Dateien aus [der neuesten Version](https://github.com/mitsuchikun-ctrl/pulp/releases/latest):

- `Pulp_0.3.1_amd64.deb` für Ubuntu 22.04 oder neuer und Debian 12 oder neuer. Öffne die Datei mit der Softwareinstallation oder führe `sudo apt install ./Pulp_0.3.1_amd64.deb` aus.
- `Pulp_0.3.1_amd64.AppImage` für andere Systeme. Erlaube das Ausführen (in den Eigenschaften der Datei oder mit `chmod +x`) und öffne sie. Wenn gemeldet wird, dass FUSE fehlt, installiere `libfuse2` oder starte sie mit `--appimage-extract-and-run`.

Benötigt einen 64-Bit-PC (x86-64).

Wie unter Windows gibt es oben links einen Menüknopf.

Pulp verwendet auf Mac, Windows und Linux die Sprache des Systems. Auf dem Mac legst du eine andere nur für Pulp unter **Systemeinstellungen > Allgemein > Sprache & Region > Apps** fest.

## Rechtsklick

Auf dem Mac klickst du im Finder mit der rechten Maustaste auf ein PDF und wählst **Dienste > Mit Pulp komprimieren**.

Unter Windows klickst du im Explorer mit der rechten Maustaste auf ein PDF und wählst **Mit Pulp komprimieren** (unter Windows 11 bei **Weitere Optionen anzeigen**). Du kannst mehrere Dateien auf einmal auswählen. Die Installation ändert nie deine Standard-App für PDFs.

Unter Linux fügt das .deb **Mit Pulp komprimieren** zum Rechtsklickmenü in Dateien (GNOME), Dolphin und Nemo hinzu. Dateien braucht dafür `python3-nautilus`, das apt standardmäßig mitinstalliert. Erscheint der Eintrag noch nicht, melde dich ab und wieder an oder starte die Dateiverwaltung neu. Das AppImage fügt der Dateiverwaltung nichts hinzu. Die Installation ändert nie deine Standard-App für PDFs.

## So funktioniert es

**Verlustfrei** lässt jede Seite genau so aussehen wie vorher und spart Platz, indem die Datei dichter gepackt wird. **Ausgewogen**, **Minimal** und **Zielgröße** bauen gescannte Seiten und reine Bildseiten in Ebenen neu auf: scharfer Text, seine Tintenfarben und ein weicher Hintergrund. Text behält die Schärfe des Originals, bis 300 dpi, und sinkt nur dann auf 200 oder 150 dpi, wenn die Grenze anders nicht erreichbar ist. Pulp sagt es dir.

## Grenzen

- Bei kleinen Grenzen können Text unter Stempeln, weiße Schrift auf dunklem Grund und dünne farbige Linien unscharf werden. Vergleiche vor dem Senden.
- Die kleinste lesbare Kopie kann trotzdem über der Grenze liegen.
- Vor allem an wenigen Scans getestet.
- Die Sprachen außer Englisch sind maschinell übersetzt. Korrekturen sind willkommen.
- Die Windows-Version wurde auf Maschinen von GitHub mit Windows Server 2022 und 2025 getestet, noch nicht auf einem PC zu Hause.
- Das .deb und das AppImage für Linux wurden auf Ubuntu-Maschinen von GitHub getestet (.deb unter 22.04 und 24.04, AppImage unter 24.04). Unter Fedora, Debian 12 und Arch wurde beim AppImage nur geprüft, ob es startet und eine Datei komprimiert. Auf einem PC zu Hause wurde noch nichts davon getestet.

## Selbst bauen

Du brauchst Rust (Version aus `rust-toolchain.toml`) und Node.

### Mac

Außerdem brauchst du die Xcode Command Line Tools.

```sh
npm install         # Abhängigkeiten installieren
npm run dev         # App starten
npm run build       # .app bauen
npm test            # Tests ausführen
bash tools/dmg.sh   # universelles DMG (braucht beide Rust-Ziele für macOS)
```

### Windows

Außerdem brauchst du die Visual Studio Build Tools.

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

Unter Ubuntu brauchst du außerdem diese Pakete.

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## Danksagungen und Lizenz

- Die Engine basiert auf [Darkline](https://github.com/anomalyco/darkline) von Anomaly (MIT OR Apache-2.0).
- Sie enthält jpegli von Google (BSD-3-Clause).
- Weiterer Code von Dritten steht in [THIRD_PARTY.md](../../THIRD_PARTY.md).
- Das AppImage enthält Systembibliotheken (WebKitGTK, GTK und weitere) unter deren eigenen Lizenzen, die darin liegen.

Pulp steht unter der GPL-3.0-or-later: siehe [LICENSE](../../LICENSE). Du darfst es nutzen, ändern, weitergeben und verkaufen; wer es weitergibt, muss den Quellcode unter derselben Lizenz mitgeben.

Versionen bis 0.3.0 wurden unter der MIT-Lizenz veröffentlicht.
