# PrismHub para PC

Workspace Rust do hub no PC (Windows primeiro nesta base; Linux vem depois).

- `crates/prism-engine`: motor copiado do `prismview-engine` do PrismView, só com o que o hub usa: GPU (wgpu em DX12), compositor de quads SDF, texto (glyphon + cosmic-text), vidro óptico com blur Kawase, governor de FPS/energia e cache de imagens. `core/` não importa código de SO; `platform/windows` só resolve fontes pelo Registro.
- `crates/prism-library`: leitor de jogos. Lojas e serviços (Steam e atalhos não Steam, Epic, GOG, Xbox/Game Pass, EA, Ubisoft, Battle.net, itch, Amazon, Riot, Rockstar, HoYoPlay), emuladores por perfil em dados (`emu/profiles.json`, 23 perfis), jogos fora de loja e ports por nota de 0 a 100 (engine, crack/emulador de Steam, APIs gráficas, atalhos, entradas de desinstalação), outros hubs só por importação manual (LaunchBox, Heroic, app Xbox). Snapshot binário com scan incremental em paralelo, união de duplicatas, busca refinada e o modelo do menu "Adicionar jogo". Teste no PC: `cargo run -p prism-library --bin prism-scan -- --sug --menu`.
- `apps/prismhub`: o executável. Janela Win32 com DPI por monitor e barra escura, laço sob demanda (desenha só em `WM_PAINT`) e um quadro de prova (fundo, card com sombra, título).

Novas crates (UI, biblioteca de jogos) entram em `crates/<nome>` e já fazem parte do workspace pelo glob de `members`. A UI se liga ao app em `App::build_frame` (empurra quads no `Canvas`) e `App::key_down`.

```
cargo run -p prismhub
```
