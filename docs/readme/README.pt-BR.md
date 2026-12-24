[English](../../README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Português (Brasil)** · [Русский](README.ru.md) · [ไทย](README.th.md)

<p align="center">
  <img src="../../src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

Faça um PDF caber num limite de tamanho, no seu Mac ou PC com Windows ou Linux, e sem internet.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/04-ready-dark-460x600.png"><img src="../../docs/screens/04-ready-light-520x640.png" width="360" alt="Pronto para comprimir"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="../../docs/screens/13-done-dark-460x600.png"><img src="../../docs/screens/13-done-light-520x640.png" width="360" alt="Cópia concluída"></picture>
</p>

<p align="center">
  <img src="../../docs/screens/windows.png" width="360" alt="Pulp no Windows com uma cópia concluída">
</p>

## O que ele faz

- **Por tamanho:** informe um limite e o Pulp busca a melhor qualidade que caiba nele.
- **Equilibrado**, **Mínimo** e **Sem perdas** quando não há limite.
- Uma estimativa do resultado antes de começar.
- **Comparar** o original e a cópia, página por página.
- Vários arquivos de uma vez.
- Um item no menu de clique direito do Finder, do Explorador de Arquivos e, com o .deb, dos gerenciadores de arquivos do Linux.
- Funciona sem internet. Nunca altera o original.
- A única conexão de rede é a busca por atualizações, só quando você a escolhe (no Mac, **Pulp > Buscar Atualizações…**; no Windows e no Linux, **Verificar atualizações…** no botão de menu); nada sobre você, seus arquivos ou seu computador é enviado.

## Resultados

O Pulp mede o que cada página contém e a compacta de acordo. Páginas digitalizadas e páginas que são só imagem são as que mais encolhem, porque o texto nítido, as cores da tinta e o fundo são guardados separadamente, cada um na forma que lhe convém. Sem perdas apenas compacta melhor os mesmos pixels.

| Documento | Original | Equilibrado | Mínimo | Sem perdas |
|---|---:|---:|---:|---:|
| Relatório de um site, cada página é uma imagem, 71 páginas | 46,4 MB | 3,5 MB | 1,8 MB | 41,8 MB |
| Digitalização colorida salva como imagens simples, 78 páginas | 44,7 MB | 5,5 MB | 3,2 MB | 35,3 MB |
| Digitalização colorida já comprimida pelo scanner, 78 páginas | 4,7 MB | 4,1 MB | 2,8 MB | 4,2 MB |
| Contrato digitalizado já comprimido pelo scanner, 12 páginas | 508 KB | 431 KB | 292 KB | 455 KB |

Medido com o Pulp 0.3 em quatro documentos reais. Os seus darão outros números: um PDF feito de texto de verdade tem pouco a economizar, e com Equilibrado e Mínimo vale abrir **Comparar** antes de enviar.

## Instalação

### Mac

1. Baixe `Pulp-0.3.1.dmg` na [versão mais recente](https://github.com/mitsuchikun-ctrl/pulp/releases/latest).
2. Abra-o e arraste o Pulp para Aplicativos.
3. O Pulp não é autenticado (notarizado) pela Apple, então o macOS bloqueia a primeira abertura. Abra **Ajustes do Sistema > Privacidade e Segurança** e escolha **Abrir Mesmo Assim**.

Requer macOS 12 ou posterior, em Apple silicon ou Intel.

### Windows

1. Baixe `Pulp_0.3.1_x64-setup.exe` na [versão mais recente](https://github.com/mitsuchikun-ctrl/pulp/releases/latest) e execute-o.
2. O Pulp não tem um certificado de assinatura pago, então o Windows mostra **O Windows protegeu o computador** (Windows protected your PC). Escolha **Mais informações** (More info) e depois **Executar assim mesmo** (Run anyway).
3. O Pulp é instalado só para o seu usuário e não precisa de permissão de administrador.

Requer Windows 10 ou 11 de 64 bits. O Pulp usa o Microsoft Edge WebView2: o Windows 11 já o tem e, se faltar, o instalador o adiciona (isso precisa de internet uma vez).

O botão de menu no canto superior esquerdo tem **Verificar atualizações…**, **Agradecimentos** e **Sobre o Pulp**.

### Linux

Baixe um destes dois arquivos na [versão mais recente](https://github.com/mitsuchikun-ctrl/pulp/releases/latest):

- `Pulp_0.3.1_amd64.deb` para Ubuntu 22.04 ou posterior e Debian 12 ou posterior. Abra-o com o instalador de programas ou execute `sudo apt install ./Pulp_0.3.1_amd64.deb`.
- `Pulp_0.3.1_amd64.AppImage` para outros sistemas. Permita que ele seja executado (nas propriedades do arquivo ou com `chmod +x`) e abra-o. Se aparecer que falta o FUSE, instale o `libfuse2` ou inicie com `--appimage-extract-and-run`.

Requer um PC de 64 bits (x86-64).

Como no Windows, há um botão de menu no canto superior esquerdo.

O Pulp usa o idioma do sistema no Mac, no Windows e no Linux. No Mac, para escolher outro só para o Pulp: **Ajustes do Sistema > Geral > Idioma e Região > Aplicativos**.

## Clique direito

No Mac, clique com o botão direito num PDF no Finder e escolha **Serviços > Comprimir com o Pulp**.

No Windows, clique com o botão direito num PDF no Explorador de Arquivos e escolha **Comprimir com o Pulp** (no Windows 11, fica em **Mostrar mais opções**). Dá para selecionar vários arquivos de uma vez. A instalação nunca muda o seu aplicativo padrão de PDF.

No Linux, o .deb adiciona **Comprimir com o Pulp** ao menu de clique direito do Arquivos (GNOME), Dolphin e Nemo. O Arquivos precisa do `python3-nautilus`, que o apt instala junto por padrão. Se o item ainda não aparecer, saia da sessão e entre de novo, ou reinicie o gerenciador de arquivos. O AppImage não adiciona nada ao gerenciador de arquivos. A instalação nunca muda o seu aplicativo padrão de PDF.

## Como funciona

**Sem perdas** mantém cada página exatamente como ela é e economiza compactando melhor o arquivo. **Equilibrado**, **Mínimo** e **Por tamanho** reconstroem em camadas as páginas digitalizadas e as que são só imagem: texto nítido, as cores da tinta e um fundo suave. O texto mantém a nitidez do original, até 300 dpi; só cai para 200 ou 150 dpi quando não há outro jeito de cumprir o limite, e o Pulp avisa.

## Limitações

- Com limites pequenos, texto sob carimbos, texto branco em fundo escuro e linhas finas coloridas podem perder nitidez. Compare antes de enviar.
- A menor cópia legível ainda pode passar do limite.
- Testado principalmente com poucos documentos digitalizados.
- Os idiomas além do inglês foram traduzidos por máquina. Correções são bem-vindas.
- A versão para Windows foi testada em máquinas do GitHub com Windows Server 2022 e 2025, ainda não em um PC doméstico.
- O .deb e o AppImage para Linux foram testados em máquinas Ubuntu do GitHub (22.04 e 24.04 para o .deb, 24.04 para o AppImage). No Fedora, no Debian 12 e no Arch, só foi verificado que o AppImage abre e comprime um arquivo. Nada disso foi testado ainda em um PC doméstico.

## Compilar a partir do código

Você precisa do Rust (a versão em `rust-toolchain.toml`) e do Node.

### Mac

Também precisa das ferramentas de linha de comando do Xcode.

```sh
npm install         # instalar dependências
npm run dev         # executar o app
npm run build       # gerar o .app
npm test            # rodar os testes
bash tools/dmg.sh   # DMG universal (precisa dos dois alvos Rust para macOS)
```

### Windows

Também precisa das ferramentas de build do Visual Studio.

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

No Ubuntu, você também precisa destes pacotes.

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## Créditos e licença

- O mecanismo é baseado no [Darkline](https://github.com/anomalyco/darkline), da Anomaly (MIT OR Apache-2.0).
- Inclui o jpegli, do Google (BSD-3-Clause).
- Os demais códigos de terceiros estão em [THIRD_PARTY.md](../../THIRD_PARTY.md).
- O AppImage leva bibliotecas do sistema (WebKitGTK, GTK e outras) sob suas próprias licenças, que estão dentro dele.

O Pulp é distribuído sob a licença GPL-3.0-or-later: veja [LICENSE](../../LICENSE). Você pode usar, modificar, compartilhar e vender; quem o repassar precisa fornecer o código-fonte sob a mesma licença.

As versões até a 0.3.0 foram publicadas sob a licença MIT.
