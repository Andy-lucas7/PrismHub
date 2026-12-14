# PrismHub
LuxCore - PrismHub

Hub nativo para Android em **Kotlin + Jetpack Compose**, criado na mesma identidade visual monocromática de vidro óptico e tokens canônicos de movimento de **PrismView** e **PrismLock**.

## Principais Recursos

- **Identidade Prism (Monocromático Carbono + Vidro Óptico)**:
  - Paleta OLED `#000000` / `#0D0D0F` / `#141418`, bordas vítreas e CTAs em `#FFFFFF` com fontes empacotadas (`Outfit`, `Inter`, `JetBrains Mono`, `Space Grotesk`).
  - Abertura holográfica com shaders AGSL (`PrismHeroIntro`) e expansão em portal (`LaunchPortalOverlay`).
  - Fundo ambiente pré-desfocado (`bakeTinyAmbientBitmap` em `Bitmap.Config.HARDWARE`) para crossfades sem jank e respeito a movimento reduzido.
- **3 Modos de Visualização (Retrato e Paisagem)**:
  - **PS5 Style**: Barra superior de seleção e palco em tela cheia com **Fundo + Logo/Nome** (sem ícone poluindo a capa).
  - **Carrossel**: Pager com física de mola, inclinação 3D e gestos verticais (**↑ Arte Steam / ↓ Jogar**), exibindo **Fundo + Logo/Nome**.
  - **Grade**: Grid adaptativo em retrato e paisagem exibindo **Fundo + Logo/Nome + Ícone do App**.
- **Organização Unificada**:
  - **Jogos**: Diferencia automaticamente apps instalados via loja oficial (`LOJA`) de ports de recompilação/sideload (`PORT · APK`), com sub-filtros (`Todos`, `Loja`, `Ports & APKs`, `Favoritos`).
  - **Emuladores**: Detecção automática de emuladores de Switch 1/2, PC (`Winlator`, `MiceWine`, `Mobox`), PS3 (`RPCSX`, `APS3E`), PS4 (`ShadPS4`), PS2 e Portáteis/Retro.
  - **Hubs**: Integração para launchers externos como **GameHub**, **GameNative**, **Steam Link**, **Moonlight/Artemis**, **Daijisho**, **ES-DE** e **PS Remote/PXPlay**.
  - **Consoles**: Seção dedicada por plataforma (`Switch 1`, `Switch 2`, `PC`, `PS3`, `PS4`, `PS2`, `Retro`) com atalhos diretos para emuladores instalados e biblioteca própria.
- **Construtor Estilo Steam para APKs e Ports**:
  - Seletor de arquivo `.apk` ou caminho manual (com leitura automática de pacote, nome e ícone via `ApkArchiveInspector`), seleção de apps/ports já instalados, e slots para **Fundo Hero**, **Logo transparente (PNG/WebP)** com controle de escala, e **Ícone**.
- **Toque + Controle Físico Simultâneos**:
  - Suporte nativo a `KeyEvent` e eixos analógicos / D-Pad Hat (`MotionEvent`), com legenda interativa (`[A] Jogar`, `[X] Arte Steam`, `[Y] + APK`, `[L1/R1]` seções, `[L2/R2]` layout, `[B]` voltar).

## Build e Testes

```powershell
.\gradlew.bat generateMotionTokens testDebugUnitTest assembleDebug
```
