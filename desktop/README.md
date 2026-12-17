# PrismHub para PC

Workspace Rust do hub no PC (Windows primeiro nesta base; Linux vem depois).

- `crates/prism-engine`: motor copiado do `prismview-engine` do PrismView, só com o que o hub usa: GPU (wgpu em DX12), compositor de quads SDF, texto (glyphon + cosmic-text), vidro óptico com blur Kawase, governor de FPS/energia e cache de imagens. `core/` não importa código de SO; `platform/windows` só resolve fontes pelo Registro.
- `apps/prismhub`: o executável. Janela Win32 com DPI por monitor e barra escura, laço sob demanda (desenha só em `WM_PAINT`) e um quadro de prova (fundo, card com sombra, título).

Novas crates (UI, biblioteca de jogos) entram em `crates/<nome>` e já fazem parte do workspace pelo glob de `members`. A UI se liga ao app em `App::build_frame` (empurra quads no `Canvas`) e `App::key_down`.

```
cargo run -p prismhub
```
