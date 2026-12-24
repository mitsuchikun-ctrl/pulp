[English](../../README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · **Français** · [Deutsch](README.de.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

Faites tenir un PDF sous une taille limite, sur votre Mac ou votre PC Windows ou Linux, hors ligne.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/04-ready-dark-460x600.png"><img src="../../docs/screens/04-ready-light-520x640.png" width="360" alt="Prêt à compresser"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/13-done-dark-460x600.png"><img src="../../docs/screens/13-done-light-520x640.png" width="360" alt="Copie terminée"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Pulp sous Windows, copie terminée">
</p>

## Ce qu’il fait

- **Taille visée :** indiquez une limite, Pulp cherche la meilleure qualité qui tient dessous.
- **Équilibré**, **Minimum** et **Sans perte** quand il n’y a pas de limite.
- Une estimation du résultat avant de commencer.
- **Comparer** l’original et la copie, page par page.
- Plusieurs fichiers à la fois.
- Une commande au clic droit dans le Finder, l’Explorateur de fichiers et, avec le .deb, les gestionnaires de fichiers Linux.
- Fonctionne hors ligne. Ne modifie jamais l’original.
- La seule requête réseau est **Rechercher les mises à jour**, uniquement à votre demande (dans le menu Pulp sur Mac, derrière le bouton de menu sous Windows et Linux) ; elle n’envoie rien sur vous, vos fichiers ou votre ordinateur.

## Résultats

Pulp mesure ce que contient chaque page et la compacte en conséquence. Les pages numérisées et les pages faites seulement d’une image rétrécissent le plus, car le texte net, les couleurs d’encre et le fond sont enregistrés séparément, chacun sous la forme qui lui convient. Sans perte ne fait que mieux compacter les mêmes pixels.

| Document | Original | Équilibré | Minimum | Sans perte |
|---|---:|---:|---:|---:|
| Rapport issu d’un site web, chaque page est une image, 71 pages | 46,4 Mo | 3,5 Mo | 1,8 Mo | 41,8 Mo |
| Numérisation couleur enregistrée en images simples, 78 pages | 44,7 Mo | 5,5 Mo | 3,2 Mo | 35,3 Mo |
| Numérisation couleur déjà compressée par le scanner, 78 pages | 4,7 Mo | 4,1 Mo | 2,8 Mo | 4,2 Mo |
| Contrat numérisé déjà compressé par le scanner, 12 pages | 508 Ko | 431 Ko | 292 Ko | 455 Ko |

Mesuré avec Pulp 0.3 sur quatre documents réels. Les vôtres donneront d’autres chiffres : un PDF fait de vrai texte a peu à gagner, et avec Équilibré et Minimum, mieux vaut ouvrir **Comparer** avant d’envoyer.

## Installation

### Mac

1. Téléchargez `Pulp-0.3.1.dmg` depuis [la dernière version](https://github.com/mitsuchikun-ctrl/pulp/releases/latest).
2. Ouvrez-le et glissez Pulp dans Applications.
3. Pulp n’est pas notarisé par Apple : macOS bloque le premier lancement. Ouvrez **Réglages Système > Confidentialité et sécurité** et choisissez **Ouvrir quand même**.

Nécessite macOS 12 ou ultérieur, sur puce Apple ou Intel.

### Windows

1. Téléchargez `Pulp_0.3.1_x64-setup.exe` depuis [la dernière version](https://github.com/mitsuchikun-ctrl/pulp/releases/latest) et lancez-le.
2. Pulp n’a pas de certificat de signature payant : Windows affiche **Windows a protégé votre ordinateur**. Choisissez **Informations complémentaires**, puis **Exécuter quand même**.
3. Pulp s’installe pour votre compte seulement, sans droits d’administrateur.

Nécessite Windows 10 ou 11 en 64 bits. Pulp utilise Microsoft Edge WebView2 : Windows 11 l’a déjà et, s’il manque, le programme d’installation l’ajoute (il faut alors internet une fois).

Le bouton de menu en haut à gauche contient **Rechercher les mises à jour…**, **Remerciements** et **À propos de Pulp**.

### Linux

Téléchargez l’un de ces deux fichiers depuis [la dernière version](https://github.com/mitsuchikun-ctrl/pulp/releases/latest) :

- `Pulp_0.3.1_amd64.deb` pour Ubuntu 22.04 ou ultérieur et Debian 12 ou ultérieur. Ouvrez-le avec l’installateur de logiciels, ou lancez `sudo apt install ./Pulp_0.3.1_amd64.deb`.
- `Pulp_0.3.1_amd64.AppImage` pour les autres systèmes. Autorisez son exécution (dans les propriétés du fichier, ou avec `chmod +x`), puis ouvrez-le. S’il signale que FUSE est absent, installez `libfuse2`, ou démarrez-le avec `--appimage-extract-and-run`.

Nécessite un PC 64 bits (x86-64).

Comme sous Windows, un bouton de menu se trouve en haut à gauche.

Pulp suit la langue du système, sur Mac, Windows et Linux. Sur Mac, pour en choisir une autre pour Pulp seul : **Réglages Système > Général > Langue et région > Applications**.

## Clic droit

Sur Mac, faites un clic droit sur un PDF dans le Finder et choisissez **Services > Compresser avec Pulp**.

Sous Windows, faites un clic droit sur un PDF dans l’Explorateur de fichiers et choisissez **Compresser avec Pulp** (sous Windows 11, dans **Afficher plus d’options**). Vous pouvez sélectionner plusieurs fichiers à la fois. L’installation ne change jamais votre application PDF par défaut.

Sous Linux, le .deb ajoute **Compresser avec Pulp** au menu du clic droit dans Fichiers (GNOME), Dolphin et Nemo. Fichiers a besoin de `python3-nautilus`, qu’apt installe en même temps par défaut. Si la commande n’apparaît pas encore, fermez la session puis rouvrez-la, ou relancez le gestionnaire de fichiers. L’AppImage n’ajoute rien au gestionnaire de fichiers. L’installation ne change jamais votre application PDF par défaut.

## Fonctionnement

**Sans perte** garde chaque page exactement telle qu’elle est et gagne de la place en compactant mieux le fichier. **Équilibré**, **Minimum** et **Taille visée** reconstruisent en couches les pages numérisées et les pages faites seulement d’une image : texte net, couleurs d’encre et fond adouci. Le texte garde la netteté de l’original, jusqu’à 300 ppp ; il ne passe à 200 ou 150 ppp que si la limite ne peut pas être tenue autrement, et Pulp le signale.

## Limites

- Avec une limite très basse, le texte sous des tampons, le texte blanc sur fond sombre et les fins traits de couleur peuvent devenir flous. Comparez avant d’envoyer.
- La plus petite copie lisible peut encore dépasser la limite.
- Testé surtout sur quelques documents numérisés.
- Les langues autres que l’anglais ont été traduites automatiquement. Les corrections sont bienvenues.
- La version Windows a été testée sur les machines Windows Server 2022 et 2025 de GitHub, pas encore sur un PC personnel.
- Le .deb et l’AppImage pour Linux ont été testés sur les machines Ubuntu de GitHub (22.04 et 24.04 pour le .deb, 24.04 pour l’AppImage). Sous Fedora, Debian 12 et Arch, on a seulement vérifié que l’AppImage s’ouvre et compresse un fichier. Rien de tout cela n’a encore été testé sur un PC personnel.

## Compiler depuis les sources

Il faut Rust (la version de `rust-toolchain.toml`) et Node.

### Mac

Il faut aussi les outils en ligne de commande de Xcode.

```sh
npm install         # installer les dépendances
npm run dev         # lancer l’app
npm run build       # construire la .app
npm test            # lancer les tests
bash tools/dmg.sh   # DMG universel (nécessite les deux cibles Rust pour macOS)
```

### Windows

Il faut aussi les outils de build Visual Studio.

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

Sous Ubuntu, il faut aussi ces paquets.

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## Crédits et licence

- Le moteur est basé sur [Darkline](https://github.com/anomalyco/darkline) d’Anomaly (MIT OR Apache-2.0).
- Il inclut jpegli de Google (BSD-3-Clause).
- Les autres codes tiers sont listés dans [THIRD_PARTY.md](../../THIRD_PARTY.md).
- L’AppImage embarque des bibliothèques système (WebKitGTK, GTK et d’autres) sous leurs propres licences, qui se trouvent à l’intérieur.

Pulp est distribué sous licence GPL-3.0-or-later : voir [LICENSE](../../LICENSE). Vous pouvez l’utiliser, le modifier, le partager et le vendre ; quiconque le transmet doit fournir le code source sous la même licence.

Les versions jusqu’à la 0.3.0 ont été publiées sous licence MIT.
