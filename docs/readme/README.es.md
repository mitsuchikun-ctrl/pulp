[English](../../README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Español** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

Haz que un PDF quepa en un límite de tamaño, en tu Mac o en un PC con Windows o Linux, y sin conexión.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/04-ready-dark-460x600.png"><img src="../../docs/screens/04-ready-light-520x640.png" width="360" alt="Listo para comprimir"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/13-done-dark-460x600.png"><img src="../../docs/screens/13-done-light-520x640.png" width="360" alt="Copia terminada"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Pulp en Windows con una copia terminada">
</p>

## Qué hace

- **Por tamaño:** indica un límite y Pulp busca la mejor calidad que quepa.
- **Equilibrado**, **Mínimo** y **Sin pérdida** cuando no hay límite.
- Un tamaño estimado antes de empezar.
- **Comparar** el original y la copia, página por página.
- Varios archivos a la vez.
- Una opción en el menú contextual del Finder, del Explorador de archivos y, con el .deb, de los gestores de archivos de Linux.
- Funciona sin conexión. Nunca modifica el original.
- La única conexión a la red es **Buscar actualizaciones**, solo cuando la eliges (en el menú Pulp en Mac, en el botón de menú en Windows y Linux); no envía nada sobre ti, tus archivos ni tu ordenador.

## Resultados

Pulp mide lo que contiene cada página y la empaqueta según eso. Las páginas escaneadas y las que solo son imagen son las que más se reducen, porque el texto nítido, los colores de tinta y el fondo se guardan por separado, cada uno en la forma que mejor le va. Sin pérdida solo empaqueta mejor los mismos píxeles.

| Documento | Original | Equilibrado | Mínimo | Sin pérdida |
|---|---:|---:|---:|---:|
| Informe de una web, cada página es una imagen, 71 páginas | 46,4 MB | 3,5 MB | 1,8 MB | 41,8 MB |
| Escaneado en color guardado como imágenes simples, 78 páginas | 44,7 MB | 5,5 MB | 3,2 MB | 35,3 MB |
| Escaneado en color ya comprimido por el escáner, 78 páginas | 4,7 MB | 4,1 MB | 2,8 MB | 4,2 MB |
| Contrato escaneado ya comprimido por el escáner, 12 páginas | 508 KB | 431 KB | 292 KB | 455 KB |

Medido con Pulp 0.3 en cuatro documentos reales. Los tuyos darán otras cifras: un PDF hecho de texto real tiene poco que ahorrar, y con Equilibrado y Mínimo conviene abrir **Comparar** antes de enviar.

## Instalación

### Mac

1. Descarga `Pulp-0.3.1.dmg` desde [la última versión](https://github.com/mitsuchikun-ctrl/pulp/releases/latest).
2. Ábrelo y arrastra Pulp a Aplicaciones.
3. Pulp no está certificado (notarizado) por Apple, así que macOS bloquea el primer arranque. Abre **Ajustes del Sistema > Privacidad y seguridad** y elige **Abrir igualmente**.

Requiere macOS 12 o posterior, con chip de Apple o Intel.

### Windows

1. Descarga `Pulp_0.3.1_x64-setup.exe` desde [la última versión](https://github.com/mitsuchikun-ctrl/pulp/releases/latest) y ejecútalo.
2. Pulp no tiene un certificado de firma de pago, así que Windows muestra **Windows protegió su PC** (Windows protected your PC). Elige **Más información** (More info) y después **Ejecutar de todas formas** (Run anyway).
3. Pulp se instala solo para tu usuario y no necesita permisos de administrador.

Requiere Windows 10 u 11 de 64 bits. Pulp usa Microsoft Edge WebView2: Windows 11 ya lo trae y, si falta, el instalador lo añade (para eso hace falta internet una vez).

El botón de menú de arriba a la izquierda contiene **Buscar actualizaciones…**, **Agradecimientos** y **Acerca de Pulp**.

### Linux

Descarga uno de estos dos archivos desde [la última versión](https://github.com/mitsuchikun-ctrl/pulp/releases/latest):

- `Pulp_0.3.1_amd64.deb` para Ubuntu 22.04 o posterior y Debian 12 o posterior. Ábrelo con el instalador de software o ejecuta `sudo apt install ./Pulp_0.3.1_amd64.deb`.
- `Pulp_0.3.1_amd64.AppImage` para otros sistemas. Permite que se ejecute (en las propiedades del archivo o con `chmod +x`) y ábrelo. Si dice que falta FUSE, instala `libfuse2` o inícialo con `--appimage-extract-and-run`.

Requiere un PC de 64 bits (x86-64).

Como en Windows, hay un botón de menú arriba a la izquierda.

Pulp usa el idioma del sistema en Mac, Windows y Linux. En un Mac, para darle otro solo a Pulp: **Ajustes del Sistema > General > Idioma y región > Aplicaciones**.

## Clic derecho

En un Mac, haz clic derecho en un PDF en el Finder y elige **Servicios > Comprimir con Pulp**.

En Windows, haz clic derecho en un PDF en el Explorador de archivos y elige **Comprimir con Pulp** (en Windows 11 está en **Mostrar más opciones**). Puedes seleccionar varios archivos a la vez. La instalación nunca cambia tu aplicación predeterminada para PDF.

En Linux, el .deb añade **Comprimir con Pulp** al menú contextual de Archivos (GNOME), Dolphin y Nemo. Archivos necesita `python3-nautilus`, que apt instala junto con Pulp de forma predeterminada. Si la opción aún no aparece, cierra la sesión y vuelve a entrar, o reinicia el gestor de archivos. El AppImage no añade nada al gestor de archivos. La instalación nunca cambia tu aplicación predeterminada para PDF.

## Cómo funciona

**Sin pérdida** deja cada página exactamente como se ve y ahorra empaquetando mejor el archivo. **Equilibrado**, **Mínimo** y **Por tamaño** reconstruyen en capas las páginas escaneadas y las que solo tienen imagen: texto nítido, sus colores de tinta y un fondo suave. El texto conserva la nitidez del original, hasta 300 ppp; baja a 200 o 150 ppp solo si no hay otra forma de cumplir el límite, y Pulp te avisa.

## Limitaciones

- Con límites pequeños pueden perder nitidez el texto bajo sellos, el texto blanco sobre fondo oscuro y las líneas finas de color. Compara antes de enviar.
- La copia legible más pequeña puede seguir superando el límite.
- Se ha probado sobre todo con unos pocos escaneados.
- Los idiomas distintos del inglés son traducción automática. Se agradecen las correcciones.
- La versión para Windows se ha probado en máquinas de GitHub con Windows Server 2022 y 2025, todavía no en un PC doméstico.
- El .deb y el AppImage para Linux se han probado en máquinas de GitHub con Ubuntu (22.04 y 24.04 para el .deb, 24.04 para el AppImage). En Fedora, Debian 12 y Arch solo se ha comprobado que el AppImage se abre y comprime un archivo. Nada de esto se ha probado todavía en un PC doméstico.

## Compilar desde el código

Necesitas Rust (la versión de `rust-toolchain.toml`) y Node.

### Mac

También necesitas las herramientas de línea de comandos de Xcode.

```sh
npm install         # instalar dependencias
npm run dev         # ejecutar la app
npm run build       # compilar la .app
npm test            # ejecutar las pruebas
bash tools/dmg.sh   # DMG universal (necesita los dos destinos de Rust para macOS)
```

### Windows

También necesitas las herramientas de compilación de Visual Studio.

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

En Ubuntu también necesitas estos paquetes.

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## Créditos y licencia

- El motor se basa en [Darkline](https://github.com/anomalyco/darkline) de Anomaly (MIT OR Apache-2.0).
- Incluye jpegli de Google (BSD-3-Clause).
- El resto del código de terceros figura en [THIRD_PARTY.md](../../THIRD_PARTY.md).
- El AppImage incluye bibliotecas del sistema (WebKitGTK, GTK y otras) con sus propias licencias, que van dentro de él.

Pulp se distribuye bajo la licencia GPL-3.0-or-later: consulta [LICENSE](../../LICENSE). Puedes usarlo, modificarlo, compartirlo y venderlo; quien lo distribuya debe ofrecer el código fuente bajo la misma licencia.

Las versiones hasta la 0.3.0 se publicaron bajo la licencia MIT.
