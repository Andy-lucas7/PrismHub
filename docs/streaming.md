# Transmissão do PrismHub PC para o celular

Especificação da transmissão de jogos na rede local: o jogo roda no PC, a imagem e o som vão para o
app Android, e os comandos voltam do celular para o PC. Este arquivo manda no comportamento, no
protocolo e nas telas. Quando o código e o arquivo discordarem, um dos dois está errado e precisa ser
corrigido no mesmo commit.

A implementação é própria. O Moonlight serve de referência de produto (quais opções fazem falta,
quais decisões funcionam). Nenhum código dele ou do Sunshine é copiado ou traduzido.

---

## 1. Princípios

1. **Latência antes de tudo.** Entre perder um quadro e atrasar todos, perde-se o quadro. Nenhuma
   fila guarda mais de um quadro em nenhum ponto do caminho.
2. **Bitrate de rede local.** O padrão é alto (até 150 Mbps, com teto de 300), porque a rede é a da
   casa. Quem limita é o Wi-Fi do celular, e o app mostra quando isso acontece.
3. **Comando nunca se perde.** Vídeo perdido some no quadro seguinte. Botão perdido é pulo que não
   saiu. Os comandos têm confirmação e reenvio próprios.
4. **O PC só faz conexões de saída.** Assim não há aviso do Firewall do Windows, regra a criar nem
   pedido de administrador, inclusive com a rede marcada como pública.
5. **Só entra quem tem o código.** Tudo que controla o PC é cifrado e autenticado.
6. **O app fala o que está acontecendo.** Se o monitor é 1080p e a pessoa pediu 2K, ela lê isso.

### O que "0 latência" quer dizer aqui

Zero literal não existe: um monitor de 60 Hz já leva até 16,7 ms para mostrar o próximo quadro. A
meta é ficar abaixo do que a mão percebe, com cada etapa medida e visível no painel de desempenho.

| Etapa | Meta (1080p, 120 fps) | Teto aceitável |
|---|---|---|
| Captura e conversão no PC | 1 ms | 2 ms |
| Codificação (NVENC) | 3 ms | 6 ms |
| Envio e Wi-Fi 5/6 GHz | 3 ms | 8 ms |
| Decodificação no celular | 5 ms | 12 ms |
| Espera pela tela do celular | 4 ms em média | 8 ms a 120 Hz |
| **Imagem, do PC ao celular** | **cerca de 16 ms** | **36 ms** |
| Comando, do toque ao PC | 2 ms | 6 ms |

São metas de projeto. Os números medidos ficam na seção 14.

---

## 2. Os caminhos de uso

### A. Já estou jogando no PC

1. O PrismHub PC está aberto e um jogo iniciado por ele está rodando.
2. No celular, com o PrismHub aberto na mesma rede, desliza da borda um **card do jogo**, com a
   capa, o nome do jogo e "Jogando em NOME-DO-PC".
3. Toque no card: o celular mostra um **código de 6 caracteres**, com letras maiúsculas e números.
4. No PC, abro o menu de sobreposição e escolho **Transmitir**. Abre o campo do código.
5. Digito o código. O PC acha, entre todos os celulares da rede, o que gerou aquele código e conecta.
6. A imagem aparece no celular.

### B. Quero escolher o jogo antes

1. No hub do PC, menu rápido › **Transmitir** (no lugar de "Luz noturna").
2. Abre a **grade de jogos**. Escolho um.
3. O popup pede o código. Enquanto ele está aberto, o PC anuncia o jogo escolhido, e o card aparece
   no celular com "Pronto para transmitir de NOME-DO-PC".
4. Toque no card, o código aparece, digito no PC.
5. O PC conecta, abre o jogo e começa a transmitir. O celular mostra a capa até a imagem chegar.

Se já houver um jogo rodando, ele é o primeiro da grade, com a marca "Jogando agora", e escolhê-lo
pula a abertura.

### C. Aparelhos já pareados

Depois do primeiro pareamento pelo código, o PC e o celular se reconhecem (seção 4.1):

- Com um jogo aberto no PC, o card do jogo aparece no celular e o toque começa a transmitir, **sem
  código**.
- Com o PrismHub PC aberto, mesmo escondido na bandeja, aparece no topo do celular o card
  **"Jogar no PC"**. O toque mostra a biblioteca atual do PC; escolher um jogo abre o jogo no PC e
  começa a transmitir, sem código.

### Encerrar

- No celular: botão voltar duas vezes, ou menu do player › **Encerrar transmissão**.
- No PC: menu rápido, ou menu de sobreposição › **Parar transmissão**.
- Fechar o jogo no PC encerra a transmissão. O jogo continua aberto quando só a transmissão acaba.
- App em segundo plano no celular: o vídeo pausa, o PC fica descoberto e a sessão espera 60 segundos.
  Passado o minuto, a transmissão acaba e o jogo aberto pelo celular fecha. O editor de controles não
  conta como saída, e queda de rede não fecha o jogo.

---

## 3. Descoberta na rede

O PC manda um **anúncio** UDP para a porta fixa **47650** do endereço de broadcast de cada placa de
rede ativa (placas virtuais e VPN ficam de fora), e só quando há o que anunciar:

| Estado | Quando | Intervalo |
|---|---|---|
| `playing` | jogo aberto pelo PrismHub em execução | 1 s |
| `offer` | popup do código aberto | 250 ms |
| `idle` | há celular pareado e nada para anunciar | 1,5 s |
| `bye` | o jogo fechou ou o popup foi cancelado | 3 vezes, 50 ms |

Anúncio (texto UTF-8, `PRSM1` seguido de JSON):

```json
{"v":1,"pc":"9f2c4b…","name":"NOME-DO-PC","state":"playing","title":"Nome do jogo","art":"16 hex","monitor":{"w":1920,"h":1080,"hz":120}}
```

- `pc`: identificador aleatório de 16 bytes, criado uma vez por instalação.
- `art`: os 8 primeiros bytes do SHA-256 da capa em JPEG (320×480 no máximo, qualidade 85).
- `monitor`: resolução e hertz atuais do monitor do jogo, lidos a cada anúncio.
- `knows`: identificadores dos celulares pareados (até 16).

O celular responde em unicast, para o endereço e a porta de onde veio o anúncio:

```json
{"v":1,"phone":"…","name":"Pixel 8","tcp":41235,"want":"16 hex","code":true,"salt":"32 hex"}
```

- `tcp`: porta do servidor do celular. `want`: capa que falta. `code`: há um código na tela.
- `salt`: 16 bytes novos a cada código.
- `call`: identificador do PC que o celular pareado quer que conecte agora.

**A resposta passa pelo firewall** porque é a volta de uma conversa que o PC começou. Se em 1,5 s
com o popup aberto nenhum celular responder, o PC repete o anúncio em unicast para cada endereço da
sub-rede (até 254), o que também resolve roteadores que descartam broadcast.

**No celular** a escuta existe só com o app em primeiro plano, com `MulticastLock`. O card some 4 s
depois do último anúncio, ou na hora com o `bye`. Com mais de um PC jogando, os cards empilham e o
mais recente fica por cima.

**Privacidade.** O nome do jogo e a capa ficam visíveis para quem está na mesma rede. As duas pontas
têm chave para desligar: "Mostrar na rede o que estou jogando" no PC e "Mostrar jogos da rede" no
celular.

---

## 4. Pareamento pelo código

### O código

- 6 caracteres de `23456789ABCDEFGHJKMNPQRSTUVWXYZ` (31 símbolos). Ficam de fora 0, O, 1, I e L, que
  se confundem na leitura.
- Sempre com pelo menos um número e uma letra. Sorteio com `SecureRandom`.
- Vale 2 minutos. Um anel em volta mostra o tempo, e um novo código nasce quando o anterior vence.
- Vale uma vez. Depois de 8 tentativas erradas ele é trocado.

### Como o PC acha o celular certo

O PC tenta o mesmo código, ao mesmo tempo, com todos os celulares que disseram `code:true`. Só o que
gerou aquele código confirma. Os outros recusam sem descobrir qual código foi digitado, e o PC não
descobre o código deles.

Isso é feito com **SPAKE2 sobre P-256 com SHA-256 e HMAC** (RFC 9382). O código nunca viaja pela
rede, nem cifrado, e quem grava o tráfego não consegue testar códigos depois. Cada tentativa custa
uma conexão, e o limite de 8 torna o chute inviável: são 887 milhões de combinações.

```
w  = HKDF-SHA256(ikm = código, salt = salt, info = "prismhub-stream-v1 w" || pc || phone, 48 bytes) mod n
PC      → celular : pA = w·M + x·G
celular → PC      : pB = w·N + y·G
PC      → celular : cA = HMAC(KcA, TT)       o celular confere primeiro
celular → PC      : cB = HMAC(KcB, TT)       só responde se cA estiver certo
```

Identidades do transcrito: A = `"prismhub-pc:" + pc`, B = `"prismhub-phone:" + phone`.

### Chaves da sessão

`HKDF-SHA256(ikm = Ke, info = "prismhub-stream-v1 keys")` gera, nesta ordem, quatro chaves AES-128 e
quatro sais de 4 bytes (controle PC→celular, controle celular→PC, mídia PC→celular, comandos
celular→PC) e, por fim, os 4 bytes que marcam os pacotes UDP da sessão. Tudo usa **AES-128-GCM**, com nonce `sal (4) || contador (8)`. Um contador nunca se
repete na mesma chave.

---

### 4.1 Aparelhos pareados

Quando o código confere, as duas pontas guardam uma chave que não muda:
`HKDF-SHA256(Ke, "prismhub-stream-v1 link")`, 32 bytes. Cada lado guarda até 16 aparelhos, com nome
e data da última conexão. O PC grava em `paired-phones.json`; o celular, nas preferências do app.

O celular considera um PC pareado quando tem a chave dele **e** está na lista `knows` do anúncio.
Esquecer o aparelho em qualquer um dos lados faz a próxima conexão pedir o código de novo.

Sem código, o celular pede (`call`), o PC disca e os dois provam que têm a chave, em quadros do
tipo 1:

```
PC → celular : {"t":"hi","v":1,"pc","name","n": na}
celular → PC : {"t":"hi","n": nb,"c": prova("phone")}     ou {"t":"no"}
PC → celular : {"t":"confirm","c": prova("pc")}
prova(quem)  = HMAC(chave, "prismhub-stream-v1 " || quem || na || nb || pc || phone)
Ke da sessão = HKDF-SHA256(ikm = chave, salt = na || nb, info = "prismhub-stream-v1 session")[16]
```

As quatro chaves saem desse `Ke` como na sessão com código. A primeira mensagem cifrada do celular
diz o que ele quer: `client` (transmitir; `game` opcional escolhe o jogo da biblioteca) ou `library`
(`have`: hashes das capas que ele já tem). A biblioteca volta como
`{"t":"library","games":[{id,title,art}]}`, as capas que faltam em quadros do tipo 2 e
`{"t":"end"}`. Se o PC não atender em 6 s, o celular volta ao código.

---

## 5. Conexão de controle (TCP)

O PC conecta na porta `tcp` do celular, com `TCP_NODELAY`. Quadros: `u32 tamanho || u8 tipo || dados`,
em big-endian, com tamanho máximo de 1 MiB.

| Tipo | Conteúdo |
|---|---|
| 1 | JSON aberto (antes do pareamento) |
| 2 | capa: 8 bytes do hash e o JPEG. O celular só aceita a que pediu e confere o hash |
| 3 | JSON cifrado (depois do pareamento): `u64 contador`, dados, etiqueta. O contador só cresce |

Pareamento, em mensagens do tipo 1: `pair{pc,name,pa}` → `pair{pb}` → `confirm{c}` → `confirm{c}` ou
`no`. Se a conexão cair no meio da sessão, o PC volta à mesma porta com `resume{session}` e segue com
as mesmas chaves e contadores.

Mensagens cifradas:

| `t` | Sentido | Campos |
|---|---|---|
| `client` | celular → PC | `game` (opcional), `udp`, `codecs`, `height`, `fps`, `kbps`, `auto`, `fec`, `audio`, `mute`, `pad` (há controle físico no celular), `screen{w,h,hz}`, `wide` (ultrawide, beta) |
| `stream` | PC → celular | `codec`, `w`, `h`, `fps`, `kbps`, `title`, `monitor{w,h,hz}`, `pad`, `ds4`, `limits[]`, `vdd` (monitor virtual: `none`, `ours`, `other`, `stale` = instalado aqui, sem a resolução pedida) |
| `config` | celular → PC | mesmos campos do `client`, para mudar durante o jogo |
| `vdd` | celular → PC | `do`: `install` ou `remove` o driver do monitor virtual; `screen{w,h}` no `install` |
| `vdd` | PC → celular | `s`: `downloading`, `waiting`, `done`, `refused`, `failed`; `why`, `vdd` |
| `state` | PC → celular | `launching`, `live`, `paused` (tela segura do Windows), `ended` |
| `game` | PC → celular | `id`, `title`, `platform`: jogo da biblioteca na imagem (`id` vazio: nenhum). O celular escolhe o estilo do controle pela plataforma |
| `rumble` | PC → celular | `pad`, `low`, `high` |
| `text` | PC → celular | `on`: há um campo de texto em foco no PC |
| `pause` | celular → PC | `left`: a pessoa saiu do app (falso no editor de controles) |
| `resume`, `bye` | os dois | `bye` com `close`: fechar o jogo que o celular abriu |

Sem nenhum pacote do celular por 5 s, o PC solta todas as teclas e botões. Por 60 s, encerra.

---

## 6. Mídia e comandos (UDP)

O PC manda para a porta `udp` do celular. A volta usa o mesmo caminho. O PC manda um pacote vazio
logo depois do pareamento e a cada 500 ms, para o firewall manter a volta aberta.

Todo pacote começa por `u8 tipo || u8 marcas || u32 sessão`. Inteiros em big-endian.

### Vídeo (tipo 1), cabeçalho de 28 bytes

| Posição | Campo |
|---|---|
| 0 | tipo, marcas (bit 0 quadro completo, bit 1 paridade, bit 2 reenvio), sessão |
| 6 | `u16` sequência de envio, para contar perda |
| 8 | `u32` número do quadro |
| 12 | `u32` instante da captura em µs |
| 16 | `u32` tamanho do quadro cifrado em bytes |
| 20 | `u16` índice do fragmento |
| 22 | `u8` bloco, `u8` total de blocos |
| 24 | `u8` paridades por bloco, `u8` reservado |
| 26 | `u16` tempo no PC, da captura ao envio, em décimos de ms |

Os fragmentos têm 1344 bytes. O pacote inteiro fica em 1400, abaixo dos 1500 da rede.

**A cifra é por quadro, não por pacote.** O quadro codificado é cifrado de uma vez e só então vira
fragmentos. O celular faz uma operação de AES por quadro, e não 300, e a etiqueta do GCM confere
também a remontagem.

### Proteção contra perda

1. **Paridade (FEC).** Reed-Solomon sobre GF(256), com matriz de Cauchy. O quadro é dividido em
   blocos de até 100 fragmentos, enviados intercalados, para uma rajada de perda se espalhar por
   todos. Padrão de 10%, ajustável de 0 a 30%.
2. **Reenvio.** O celular percebe o buraco quando chega um fragmento posterior, espera 1 ms por
   reordenação e pede só o que falta. O fragmento 65535 pede o quadro inteiro, para quando nenhum
   pacote dele chegou. O PC guarda os últimos quadros por 200 ms.
3. **Recuperação.** Se o quadro não puder ser remontado no prazo (dois intervalos de quadro), o
   celular pede um quadro completo e não mostra imagem quebrada.

### Pacotes cifrados pequenos (tipos 2 a 5)

`cabeçalho (6) || u32 contador || dados cifrados || etiqueta (16)`. O cabeçalho e o contador entram
na autenticação. Cada tipo tem um espaço próprio no nonce (bits 40 a 42): áudio 0, vídeo 1, relógio 2,
comandos 3 e retorno 4, e assim contadores de tipos diferentes nunca coincidem na mesma chave.

| Tipo | Sentido | Conteúdo |
|---|---|---|
| 2 áudio | PC → celular | `u16` sequência, `u32` instante, PCM |
| 3 comandos | celular → PC | `u32` id do primeiro evento, eventos em sequência |
| 4 retorno | celular → PC | fragmentos que faltam, pedido de quadro completo, medidas |
| 5 relógio | PC → celular | último evento recebido, eco do relógio do celular, relógio do PC |

### Comandos sem perda e sem espera

Cada evento recebe um número crescente. Todo pacote leva **todos os eventos ainda não confirmados**,
então um pacote perdido é coberto pelo seguinte. Um evento novo sai na hora, sem agrupar. Sem
confirmação, o reenvio é a cada 4 ms. O PC ignora números já vistos, o que também anula repetição de
pacotes gravados.

| Evento | Dados |
|---|---|
| 1 controle | `u8` índice, `u16` botões, `u8` LT, `u8` RT, `i16` LX, LY, RX, RY (estado inteiro) |
| 2 controle saiu | `u8` índice |
| 3 mouse relativo | `i16` dx, dy |
| 4 mouse absoluto | `u16` x, y de 0 a 65535 sobre a imagem |
| 5 botão do mouse | `u8` botão, `u8` apertado |
| 6 roda | `i16` vertical, horizontal |
| 7 tecla | `u16` posição física (evdev), `u8` apertada |
| 8 texto | `u8` tamanho, UTF-8 |
| 9 tipo do controle | `u8` índice, `u8` 1 = DualShock 4, 0 = Xbox 360 |

O PC para no primeiro evento que não conhece e nunca o confirma, e tudo o que vem depois fica preso. Por isso o
celular só manda um tipo novo quando o PC diz em `stream` que o entende: o 9 depende de `ds4`.

A tecla viaja como **posição física**, e não como letra. WASD continua no lugar com qualquer layout.

---

## 7. PC: do jogo ao pacote

Uma thread dedicada, com prioridade de jogo no agendador do Windows (MMCSS), faz a sequência inteira,
sem filas entre etapas. Só uma captura roda por vez no processo: a sessão nova espera a anterior sair.

Enquanto transmite, o processo passa na frente do jogo na fila da placa de vídeo. Em AMD e Intel usa a
classe de tempo real; em NVIDIA para na alta, porque na de tempo real o driver pode travar o NVENC sem
volta, congelando a imagem e às vezes o PC.

1. **Captura.** DXGI Desktop Duplication do monitor onde o jogo está. Funciona em janela, sem bordas
   e tela cheia exclusiva. Se a tela mudar de modo ou o Windows pedir a tela segura (UAC), a captura
   é refeita e o celular mostra "O PC está em uma tela protegida".
2. **Cursor.** Só é desenhado quando o jogo o mostra.
3. **Conversão.** `ID3D11VideoProcessor`, na GPU: redimensiona e passa para NV12, BT.709 limitado.
   A imagem não passa pela memória principal.
4. **Codificação.**

| Ajuste | Valor | Motivo |
|---|---|---|
| Codificador | NVENC direto (NVIDIA) | menor latência e controle total |
| AMD | AMF direto (`amfrt64.dll` do driver) | mesma forma do NVENC: um quadro entra, um sai |
| Intel | Quick Sync direto (runtime do driver) | idem |
| Reserva | codificador de hardware do Windows (Media Foundation) | quando o direto não abre, não passa no quadro de prova ou falha no meio (até o programa fechar) |
| Codec | HEVC, ou H.264 se o celular não tiver | mais qualidade no mesmo bitrate |
| Predefinição | P4, ajuste de latência ultrabaixa | |
| Taxa | CBR, duas passadas em um quarto da resolução | |
| VBV | um quadro | nenhum quadro ocupa a rede por mais que a própria vez |
| GOP | infinito, sem quadros B, sem antecipação | não há pico periódico |
| Quadro completo | só no início e a pedido | |

5. **Envio.** Um único envio ao Windows por lote (UDP segmentation offload). O primeiro lote sai
   sem espera. Os demais são espaçados para caber em um quarto do intervalo de quadro, e assim não
   estouram a fila do roteador.

**Tela parada.** Sem mudança na imagem, o PC repete o quadro por meio segundo, para a qualidade
assentar, e depois cai para 10 por segundo.

**Limites reais.** A captura entrega no máximo a resolução e os hertz do monitor. Pedir 2K com
monitor 1080p manda 1080p. Aumentar a imagem no PC só gastaria rede. Por isso as listas do celular
terminam no que o PC tem agora, inclusive valores próprios como 144 Hz. A escolha salva não se perde:
num PC com monitor melhor ela volta a valer. Se o monitor mudar no meio do jogo, a lista e a
transmissão acompanham.

**HDR** fica fora desta fase: a imagem é convertida para SDR de 8 bits.

### Som

Captura do que toca no PC (WASAPI loopback), 48 kHz, estéreo, 16 bits, **sem compressão**, em
pacotes de 5 ms. São 1,5 Mbps, e nenhum codec soma atraso. Cada pacote vai duas vezes, a segunda
junto do pacote seguinte. A opção "Silenciar o PC" corta os alto-falantes e devolve o volume no fim.

### Comandos no PC

- **Controle:** controle virtual de Xbox 360 pelo ViGEmBus, com vibração de volta; com o estilo PS5 na tela do
  celular, pode ser um DualShock 4 (o driver não cria DualSense). Sem o driver, o
  celular avisa, com o nome do que falta, e mouse e teclado seguem funcionando.
- **Mouse e teclado:** `SendInput`. Com o ponteiro à vista, o movimento relativo vira posição absoluta (1 passo =
  1 pixel, sem a aceleração do Windows); com ele escondido vai como relativo, para a câmera dos jogos.
- **Limite do Windows:** jogos abertos como administrador ignoram mouse e teclado simulados por um
  programa comum. O controle virtual funciona neles.

---

## 8. Celular: do pacote à tela

`StreamActivity`, em tela cheia, paisagem, com tela sempre acesa e Wi-Fi em modo de baixa latência.

1. **Rede.** Uma thread com prioridade de vídeo lê para blocos já alocados. Nenhuma alocação por
   pacote, para o coletor de lixo não causar travada.
2. **Remontagem, paridade e decifração**, na mesma thread.
3. **Decodificação.** `MediaCodec` assíncrono, direto na `SurfaceView`, com `KEY_LOW_LATENCY`,
   prioridade de tempo real e as chaves equivalentes de cada fabricante quando existirem.
4. **Apresentação.**
   - *Menor latência* (padrão): o quadro vai para a tela assim que fica pronto. Se dois ficarem
     prontos juntos, só o mais novo aparece.
   - *Mais suave*: alinhado ao ritmo da tela, com até um quadro de espera.
5. **Tela.** Pede ao Android a maior taxa que case com o fps (120 Hz para 60 e 120).
6. **Leveza.** Referência: 1080p60 gastando até uns 10% a mais que um vídeo do YouTube, sem cortar
   imagem, fps nem resposta. A thread que remonta acorda no começo e no fim do quadro, e não a cada
   pacote, e o Wi-Fi deixa de entregar os broadcasts da rede durante o jogo. "Poupar bateria"
   (desligada por padrão) põe a tela na menor taxa que case com o fps e pede ao decodificador só o
   dobro dele, por alguns milissegundos a mais.
7. **Som.** `AudioTrack` de baixa latência, com fila de 10 a 25 ms, ajustada pela variação da rede.
   Pacote perdido vira silêncio com transição curta, sem estalo.

### Painel de desempenho

Uma linha discreta no canto, desligada por padrão: fps recebido e mostrado, resolução e codec,
Mbps, ms no PC, ms de rede, ms de decodificação, perda. É com ela que a latência é conferida.

---

## 9. Comandos no celular

### Quando os botões virtuais aparecem

| Situação | Botões virtuais |
|---|---|
| Nada conectado | aparecem |
| Controle conectado | somem na hora |
| Mouse ou teclado físico conectado | somem na hora |
| Aparelho desconectado | voltam |
| Toque na tela com controle conectado | não voltam (evita toque acidental) |

A regra é "Automático". As configurações também têm "Sempre" e "Nunca". A detecção usa
`InputManager`, na conexão, e não espera o primeiro botão.

### Controle virtual

- Analógico esquerdo **flutuante**: nasce onde o polegar encosta, na metade esquerda.
- Lado direito: A, B, X, Y em losango. O espaço livre da metade direita é o analógico direito.
- No modo mouse, o analógico direito fica parado no lugar e responde só ao dedo sobre ele; o resto da
  metade direita é o mouse.
- Direcional, LB, RB, LT, RT, Menu, Exibir, L3 (toque duplo no analógico esquerdo) e R3.
- Vários dedos ao mesmo tempo. Deslizar entre A e B aperta os dois na passagem.
- Área de toque maior que o desenho, vibração curta ao apertar, tamanho e opacidade ajustáveis.
- Desenho plano, com borda sutil, igual ao restante do app.

### Modos de toque sem controle virtual

- **Trackpad:** arrastar move o cursor, um toque é clique, dois dedos é clique direito, dois dedos
  arrastando é a roda, toque duplo e segurar arrasta.
- **Toque direto:** o dedo é o cursor, no ponto exato da imagem.

### Aparelhos físicos

- **Controle:** Bluetooth ou USB, até 4, com gatilhos analógicos e vibração. O botão central abre o
  menu do player.
- **Mouse:** captura do ponteiro (`requestPointerCapture`), com movimento relativo sem aceleração.
- **Teclado:** posição física por `scanCode`. Ctrl + Alt + Shift + Q abre o menu do player.
- Eventos lidos sem agrupar (`requestUnbufferedDispatch`), assim que o Android os recebe.

### Menu do player

Desliza da borda, ou botão central do controle: Continuar, Controles na tela, Modo de toque,
Teclado, Qualidade (muda sem cair), Painel de desempenho, Guia do Xbox, Encerrar transmissão.

---

## 10. Teclado virtual para quem usa controle

Vale no PC sem transmissão e também com ela.

**Regra:** um campo de texto recebeu foco **e** o último comando veio de um controle. Com mouse ou
teclado em uso, nada aparece.

- O foco é lido pela automação de interface do Windows (UI Automation): controle do tipo `Edit`, ou
  `Document`/`ComboBox` editável, que aceite texto e não seja somente leitura.
- Vale nos programas, no navegador e nos campos do próprio PrismHub.
- Jogos em geral desenham os próprios campos e não os informam ao Windows. Neles o teclado segue
  disponível pelo menu de sobreposição.
- O teclado aberto é navegável pelo controle: direcional escolhe, A digita, X apaga, Y é espaço,
  RT alterna maiúsculas, Menu confirma, B fecha.
- Fecha quando o campo perde o foco. Se a pessoa fechou com B, não reabre no mesmo campo.

| Durante a transmissão | Onde abre |
|---|---|
| Celular com controle físico | teclado do PrismHub no PC, que aparece na imagem |
| Celular sem controle físico | teclado do próprio Android |

---

## 11. Telas

### PC

- **Menu rápido:** "Transmitir" ocupa o lugar de "Luz noturna". Com transmissão ativa, vira "Parar
  transmissão" e mostra o nome do celular.
- **Grade:** capas 2:3 na ordem da biblioteca, busca no topo, "Jogando agora" primeiro. Navega com
  controle, teclado e mouse, com o mesmo anel de foco e as mesmas animações do hub.
- **Popup do código:** seis casas. Capa e nome do jogo ao lado, e a instrução "No celular, abra o
  PrismHub e toque no card do jogo". Aceita teclado e colar. Com controle, o teclado de 31 teclas já
  aparece dentro do popup. Ao completar a sexta casa conecta sozinho.
- **Mensagens do popup:**

| Situação | Texto |
|---|---|
| nenhum celular respondeu | "Nenhum celular na rede ainda. Abra o PrismHub no celular, no mesmo Wi-Fi." |
| há celular sem código | "Toque no card do jogo no celular para ver o código." |
| código errado | "Código não confere. Confira no celular." (as casas tremem e limpam) |
| conexão caiu | "O celular saiu da rede." |

- **Menu de sobreposição:** botão "Transmitir" e, ao abrir, o mesmo campo de código no painel lateral.
- **Configurações › Biblioteca:** "Celulares emparelhados", cada um com a última conexão e o botão
  "Esquecer".

### Android

- **Card do jogo na rede:** porte do card "Voltar ao jogo" do PC (mesmas proporções, borda pulsando,
  entrada pela direita).
- **Código:** seis casas grandes, o anel do tempo, a capa ao fundo escurecida e "Digite este código
  no PC". Cancelar volta.
- **Card "Jogar no PC":** ao lado do card do jogo, só para PC pareado. Abre a biblioteca do PC em
  grade de capas 2:3.
- **Configurações › Transmissão:** seção 12, e a lista "Aparelhos pareados" com "Esquecer".

---

## 12. Configurações no Android

| Opção | Valores | Padrão |
|---|---|---|
| Qualidade | Máxima, Equilibrada, Econômica, Personalizada | Equilibrada |
| Resolução | 360p, 480p, HD 720p, 900p, Full HD 1080p, 2K 1440p, 4K 2160p, até a atual do PC | 1080p |
| Quadros por segundo | 15, 30, 60, 90, 120, até os hertz atuais do PC | 60 |
| Bitrate | Automático, ou 2 a 300 Mbps | Automático |
| Codec | Automático, HEVC, H.264 | Automático |
| Apresentação | Menor latência, Mais suave | Menor latência |
| Proteção contra perda | Desligada, Baixa 10%, Alta 25% | Baixa |
| Preencher a tela | ligado, desligado | desligado |
| Som no celular | ligado, desligado | ligado |
| Silenciar o PC | ligado, desligado | desligado |
| Controles na tela | Automático, Sempre, Nunca | Automático |
| Tamanho e opacidade dos controles | 70 a 140%, 15 a 100% | 100%, 55% |
| Vibração | ligada, desligada | ligada |
| Toque na tela | Trackpad, Toque direto | Trackpad |
| Velocidade do cursor | 50 a 300% | 100% |
| Trocar A/B e X/Y | ligado, desligado | desligado |
| Painel de desempenho | ligado, desligado | desligado |
| Mostrar jogos da rede | ligado, desligado | ligado |

**Bitrate automático (HEVC, 60 fps):**

| 360p | 480p | 720p | 900p | 1080p | 1440p | 2160p |
|---|---|---|---|---|---|---|
| 8 | 12 | 30 | 45 | 65 | 100 | 180 |

A 120 fps multiplica por 1,6; a 90, por 1,3; a 30, por 0,6; a 15, por 0,4. H.264 soma 40%. O teto é
300 Mbps. Opções que o aparelho não consegue mostrar aparecem com o motivo ("a tela deste celular é
de 60 Hz"), sem bloquear a escolha.

**Acompanhando a rede.** O `kbps` que o celular pede, escolhido pelo app ou fixado à mão, é o
teto. Uma vez por segundo o PC junta três sinais: a perda informada pelo celular, o tempo que passou
esperando o envio sair (100 ms por segundo contam como perda de 2%, 250 ms como de 5%) e o atraso de
rede visto pelo celular (60 ms como 2%, 150 ms como 5%, a partir de 40 ms não sobe). Sinal fraco quase
não perde pacote no Wi-Fi: aparece como fila. Sobre esse valor:

| Perda | O PC faz |
|---|---|
| 5% ou mais | corta o bitrate para 70% |
| 2 a 5% | corta para 85% |
| 1 a 2% | mantém |
| menos de 1% por 3 s | sobe 10% do teto por segundo |

O relatório logo depois de um corte é ignorado, porque ainda mede o bitrate antigo. Se uma subida
volta a perder pacotes, a próxima espera o dobro (até 24 s). O piso é o maior entre um décimo do teto
e 3 Mbps. A troca vale no quadro seguinte, sem quadro completo nem interrupção.

---

## 13. Falhas previstas

| O que acontece | Resposta |
|---|---|
| Wi-Fi do celular em 2,4 GHz | aviso no player: "Wi-Fi 2,4 GHz: use 5 ou 6 GHz para imagem melhor" |
| Perda acima de 5% por 3 s | aviso no canto: o bitrate baixa sozinho |
| Celular mais lento que o fps pedido | descarta quadros antigos, nunca acumula |
| Rede do celular cai | tenta de novo por 60 s, com as chaves da mesma sessão |
| Jogo muda de resolução ou de monitor | captura refeita, novo `stream`, sem derrubar a sessão |
| PC sem codificador de hardware | erro claro no popup, antes de parear |
| Dois celulares com o mesmo código | probabilidade de 1 em 887 milhões; vence o primeiro que confirmar |
| PrismHub fecha durante a transmissão | teclas soltas, volume do PC devolvido, `bye` ao celular |

---

## 14. Como é testado

**Automático**

- SPAKE2 com o vetor da RFC 9382 no Rust e no Kotlin, e código errado recusado.
- Paridade: perda de qualquer combinação até o limite, e o mesmo quadro conferido nas duas linguagens.
- Pacotes: ida e volta de cada formato e entradas malformadas sem travar.
- Comandos: perda, repetição e troca de ordem sem evento perdido ou duplicado.

**No aparelho**

- Imagem: tela de teste no PC com contador de quadros, conferida no celular.
- Latência: o painel mede PC, rede e decodificação. A soma real, com a tela, é conferida filmando as
  duas telas juntas a 240 fps, porque nenhum programa enxerga o atraso do painel do celular.

**Medido no PC** (RTX 5060, Ryzen 5 5600, celular simulado na mesma máquina, imagem de teste difícil)

| Caso | Da captura ao quadro remontado, meio / p99 | Entregue |
|---|---|---|
| 1080p, 120 fps, 150 Mbps | 4,6 / 5,4 ms | 133 Mbps, nenhum quadro perdido |
| 1080p, 60 fps, 65 Mbps, 5% de perda forçada | 4,5 / 5,1 ms | 57 Mbps, 4 quadros em 218 |
| 1080p, 60 fps, codificador do Windows | 4,1 / 7,1 ms | 60 Mbps |

Rede de verdade, decodificação e tela do celular somam a isso e só saem com o aparelho.

---

## 15. Onde fica no código

| Parte | Lugar |
|---|---|
| Protocolo, pareamento, paridade, captura, codificação, som, comandos | `desktop/crates/prism-stream` |
| Grade e popup do código | `desktop/apps/prismhub/src/ui/stream.rs` |
| Botão no menu rápido | `desktop/apps/prismhub/src/screens/handheld` |
| Botão e código na sobreposição | `desktop/apps/prismhub/src/overlay` |
| Android | `app/src/main/java/com/prismhub/app/stream` |

## 16. Fora desta fase

HDR e 10 bits, AV1, jogo fora de casa (internet), microfone do celular no PC, mais de um celular ao
mesmo tempo, monitor virtual para passar do limite do monitor real e ligar o PC pela rede.

## Ultrawide (beta)

Com `wide` e a tela do celular mais larga que o monitor do PC, o quadro tem a altura pedida e a largura
na proporção do celular. O PC usa o Virtual Display Driver (26.12.3, MIT, assinado pela SignPath
Foundation), que não vem com o PrismHub: é baixado, conferido por SHA-256 e instalado quando o celular
pede, com a permissão do Windows na tela do PC.

- O driver só lê o arquivo de modos ao iniciar: a instalação grava antes as resoluções do celular que
  pediu (720, 900 e 1080 linhas). Outro formato de tela reinstala, o que reinicia o dispositivo.
- Enquanto o Windows espera um OK, a proteção de tela sai e o painel do celular fecha.
- O monitor virtual fica desligado fora da transmissão. Durante ela é ligado, vira o principal e
  recebe a janela do jogo. A mudança nunca é salva no Windows.
- A volta acontece no fim da sessão; se o app cair, pelo processo vigia (`--tela`) ou ao abrir de novo.
  Um reinício do PC também volta.
- Jogo que não vai para o monitor virtual é transmitido do monitor onde está, como sem a opção.
