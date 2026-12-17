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

## Estrutura do repositório

Monorepo: o código-fonte de todas as plataformas fica aqui; os binários vão só para as [Releases](../../releases).

```
android/   App Android (Kotlin + Jetpack Compose, Gradle)
desktop/   App PC (Rust, workspace Cargo)
  crates/prismhub-core/  Núcleo sem código de SO: modelo da biblioteca e tokens de movimento
  crates/prismhub/       Binário e camada de plataforma
shared/    Contratos comuns às duas plataformas
  design/motion.tokens.json          Tokens de movimento (Android espelha em PrismMotion.kt, Rust gera constantes no build)
  schema/library.schema.json         Formato da biblioteca (prism_library.json)
  schema/examples/                   Exemplo validado pelos testes de Android e Rust
```

Os testes das duas plataformas checam que `HubEntry` (Kotlin), `HubEntry` (Rust) e o schema têm exatamente os mesmos campos e enums. Mudou um, o CI quebra até atualizar os outros.

## Build e Testes

Android:

```powershell
cd android
.\gradlew.bat generateMotionTokens testDebugUnitTest assembleDebug
```

Desktop:

```powershell
cd desktop
cargo test
cargo run -p prismhub
```

O CI de PR roda só a plataforma afetada: mudanças em `android/` disparam o Android CI, em `desktop/` o Desktop CI (Linux, Windows e macOS), e em `shared/` os dois.

## Releases

Criar e enviar uma tag gera tudo e publica uma única Release:

```powershell
git tag v0.2.0-alpha.1
git push origin v0.2.0-alpha.1
```

| Plataforma | Runner | Arquivos |
|---|---|---|
| Android | ubuntu-latest | `.apk` assinado com a chave de release |
| Linux | ubuntu-22.04 | `.deb`, `.rpm`, `.AppImage` |
| Windows | windows-latest | instalador `.exe` (NSIS) |
| macOS | macos-latest | `.dmg` (Apple Silicon) |

Formato das tags: `vX.Y.Z`, com sufixo opcional `-alpha`, `-beta` ou `-rc` e número (`-alpha.3`). Qualquer tag `v0.*` ou com sufixo sai como **pre-release**. O `versionCode` do Android é derivado da tag e sempre cresce (alpha < beta < rc < estável). A Release inclui `SHA256SUMS.txt`.

O instalador de Windows e o `.dmg` ainda não são assinados, então o SmartScreen e o Gatekeeper mostram aviso na primeira abertura.

### Secrets necessários

Em *Settings → Secrets and variables → Actions → New repository secret*:

| Secret | Conteúdo |
|---|---|
| `PRISMHUB_KEYSTORE_BASE64` | A keystore `.jks` em base64 |
| `PRISMHUB_KEYSTORE_PASSWORD` | Senha da keystore |
| `PRISMHUB_KEY_ALIAS` | Alias da chave |
| `PRISMHUB_KEY_PASSWORD` | Senha da chave |

Para gerar o base64 no Windows (copia para a área de transferência):

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("C:\caminho\prismhub-release.jks")) | Set-Clipboard
```

Sem esses secrets a release falha de propósito, em vez de publicar um APK assinado com a chave de debug. **Nunca commite a keystore**: `*.jks` e `*.keystore` estão no `.gitignore`. Guarde um backup dela fora do repositório; sem a mesma chave, quem já instalou não recebe atualização.

Para builds locais de release, as mesmas variáveis (`PRISMHUB_KEYSTORE_FILE` com o caminho do `.jks`, mais as três senhas/alias) podem ficar em `~/.gradle/gradle.properties`.
