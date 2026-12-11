# ☠ cybergrunge — MS Paint do Windows XP em Rust

Clone do clássico **Paint do Windows XP**, feito em Rust com `egui` / `eframe`.
A interface segue o **Photoshop clássico**: cinza escuro (`#252525`,
`#303030`, bordas `#484848`), cantos quadrados (raio máx. 2px), painéis
retangulares encaixados, roxo `#8B35C8` como destaque principal e neon
`#C44AFF` / ciano `#35DDEB` só em ferramentas e efeitos glitch. Por
dentro, ele foi além do XP: tem camadas, modos de sobreposição do
Photoshop, Glitch Lab e dithering.

> O executável se chama `cybergrunge.exe` (antes era `mspaint-xp.exe`).

## Novidades da v11

- **Código quebrado em módulos:** o `main.rs` monolítico (10.002 linhas)
  virou `src/` com módulos — `blend`, `dithering`, `tools`, `adjustments`,
  `layers`, `versions`, `update`, `clipboard`, `config`, `shortcuts`,
  `themes` e `ui`. Nada de comportamento mudou, só a organização.
- **Temas (Exibir > Tema):** Cybergrunge (neon magenta/ciano), Photoshop
  Clássico (o visual atual, padrão), Affinity Escuro e Claro. A escolha
  fica salva e volta ao abrir o app.
- **Painéis estilo Photoshop/Affinity (menu Janela):** barra de ferramentas
  e painel de camadas redimensionáveis (arraste a borda), podem ser
  ocultos ou flutuantes (janelas que dá p/ mover), e "Redefinir layout"
  volta ao padrão. O painel de camadas ganhou as abas **Histórico**
  (clique num estado para voltar a ele) e **Ajustes** (botões que abrem
  os diálogos de ajuste).
- **Atalhos customizáveis (Editar > Atalhos de teclado...):** clique num
  atalho e pressione a nova combinação; fica salvo em
  `cybergrunge-config.json` ao lado do executável.
- **Autosave:** backup automático a cada 5 minutos e ao fechar, se houver
  alterações não salvas (`<nome>.autosave.cgr` ao lado do arquivo). Ao
  abrir, se o backup for mais novo que o arquivo, o app oferece
  restaurar — sem nunca sobrescrever o seu arquivo sem confirmar.
- **Presets de capa de álbum no Novo arquivo:** Capa de streaming
  3000×3000, Post 1080×1080 e Capa de CD 1500×1500.
- **Undo com limite de 30 estados** (era 25).
- **Formato .cgr v2:** o snapshot de versões agora tem magic `CGR2` +
  versão do formato; arquivos `.cgr` da v10 (`CGR1`) continuam abrindo.
- **Update com verificação SHA256:** o aviso de atualização mostra o
  hash esperado do artefato (do arquivo `SHA256SUMS` do repo) e dá p/
  conferir o `.zip` baixado antes de trocar o `.exe`.
- **Testes golden:** os 27 modos de sobreposição e os 15 modos de
  dithering têm valores esperados gravados — se um efeito mudar de
  resultado, o teste quebra. 63 testes no total.
- **Bug corrigido:** o dithering "Ruído aleatório" devolvia a imagem
  toda branca (o hash de ruído estourava em 64 bits).

## O que tem

- **Interface (Photoshop clássico):** menus tradicionais no topo,
  **barra de opções horizontal** acima do canvas (ferramenta ativa,
  tamanho, cores 1/2, Preenchido, zoom e dica da ferramenta),
  **barra de ferramentas vertical** à esquerda (botões quadrados de
  32px com **ícones desenhados em vetor, estilo Photoshop** — nada de
  emoji — nome no tooltip, seleção ativa em roxo, Glitch em neon e
  Pincel Grunge em ciano),
  **painel de camadas** à direita (abas Camadas/Canais, filtro Tipo,
  modo de sobreposição + Opacidade + Preenchimento compactos, cadeado,
  miniatura em cada linha, prévia da camada ativa, botões embaixo),
  **canvas central (prancheta) centralizado** no painel cinza
  `#252525` e paleta + barra de status embaixo. Janelas retangulares,
  bordas de 1px, scrollbars finas e título da janela com o nome do
  arquivo — com `*` quando o documento tem alterações não salvas
- **Ferramentas (barra lateral, com rolagem, 41 no total):**
  **Mover e seleção:** Mover, Seleção Retangular, Seleção Elíptica,
  Laço, Laço Poligonal (clique a clique, Esc/Enter fecha), Varinha
  Mágica, Seleção Rápida (pinta sobre o objeto), Seleção de Objeto,
  Cortar, Seleção de Demarcador (seleciona o objeto e arrasta).
  **Pintura:** Conta-gotas, Pincel, Lápis, Borracha, Pincel de
  Recuperação (cura misturando com o destino), Carimbo, Pincel de
  História (restaura o estado anterior), Desfoque, Nitidez, Smudge,
  Gradiente, Balde de Tinta, Dodge, Burn, Esponja (satura; Alt =
  dessatura). **Desenho e texto:** Caneta, Texto Horizontal, Texto
  Vertical, Formas (retângulo, elipse, triângulo, losango, estrela),
  Linha. **☠ Glitch / Cyber:** RGB Split, Glitch Brush, Pixel Sort,
  Displacement, Noise Brush, Grunge Brush, Dithering Brush, Clone
  Glitch, Warp (empurra os pixels). **Vista:** Lupa, Mão
- **Contorno do objeto selecionado:** a camada ativa ganha um contorno
  ciano com alças ao redor do conteúdo (dá p/ desligar em
  `Camadas → Mostrar contorno da camada ativa`)
- **Menu do gradiente:** botão na barra de opções quando a ferramenta
  Gradiente está ativa — tipos Linear, Radial, Refletido, Ângulo e
  Diamante, prévia ao vivo e pré-definições (Cor 1→Cor 2, Preto→Branco,
  Arco-íris, Fogo, Oceano, Vaporwave, Neon, Transparente→Cor 1)
- **Texto com outras fontes:** o diálogo de texto tem um seletor de
  fonte com as fontes instaladas no sistema (Windows: `C:\Windows\Fonts`;
  a fonte pixel 3×5 continua disponível)
- **Delete deleta a camada ativa** (mesmo que o botão 🗑 do painel)
- **Modo de sobreposição com rolagem:** o menu de modos no painel de
  camadas agora rola (27 modos) — antes os itens de baixo não davam
  p/ clicar
- **☠ Grunge rápido na barra lateral:** um clique aplica Grunge,
  Ferrugem, Arranhões, Poeira, Papel sujo, Xerox, Rasgo ou Queimado
  na camada ativa — e o Pincel Grunge desenha manchas direto na tela
- **Ajustes (menu do Photoshop, com prévia ao vivo):** Brilho/contraste,
  Níveis, Curvas, Exposição, Vibração, Matiz/saturação, Equilíbrio de
  cores, Preto e branco, Filtro de fotos, Misturador de canais,
  Pesquisa de cores, Inverter, Posterizar, Limiar, Mapa de degradê,
  Cor seletiva, Sombras/realces, Tonalização HDR, Dessaturar,
  Corresponder cores, Substituir cor e Equalizar — mexa nos sliders e
  veja o resultado na tela antes de aplicar
- **Filtros / Texturas / Distorcer:** RGB Split, Aberração cromática,
  Efeito CRT, Corrupção de sinal, Rasgo digital, Distorção
  holográfica, Artefatos de compressão, Deslocamento glitch; Concreto,
  Papel sujo, Ferrugem, Grão de filme, Xerox, Fotocópia, Tinta
  borrada, Bordas desgastadas, Impressão vintage, Papel queimado;
  Warp, Liquify, Fragmentar, Estilhaçar, Esticar, Perspectiva glitch,
  Databending
- **Imagem:** Duotone, Tritone, Quantização de cores, Mapa de degradê,
  Canais RGB (só R / só G / só B), Redução de paleta, Indexação de cor
  (Game Boy)
- **Camada:** Camada Glitch, Camada de ajuste, Camada de textura,
  Camada de ruído, Camada de deslocamento, Camada de scanlines,
  Corromper camada, Aleatorizar camada, Mesclar com glitch e todos os
  27 modos de sobreposição
- **Tipo (tipografia underground):** texto pixel 3×5 com estilos
  Desgastada, Glitch, Líquido, Contorno, Ruído, Deslocamento,
  Vertical e Glifos quebrados — e Texto ASCII (a imagem vira
  caracteres)
- **Cores:** paleta de 28 cores do XP + editor de cor (cor 1 com o botão
  esquerdo, cor 2 com o botão direito)
- **Formas:** contorno ou preenchidas, espessura de 1 a 20 px
- **Seleção:** arraste para selecionar e arraste a seleção para mover
- **Desfazer / Refazer:** `Ctrl+Z` / `Ctrl+Y` (até 30 passos, com camadas)
- **Zoom:** 25% a 800% — com `Ctrl + scroll do mouse` ou no menu Exibir
- **Imagem:** abrir, salvar, redimensionar, inverter horizontal/vertical
- **Arquivos:** PNG, JPG, GIF, WebP, BMP, TIFF, TGA, QOI, PNM e DDS
  (para abrir; para salvar: PNG, JPG, BMP, GIF, WebP, TIFF, TGA, QOI)
- **Copiar / Colar:** `Ctrl+C` copia a tela (ou a seleção) e `Ctrl+V`
  cola uma imagem da área de transferência como camada nova, já em
  transformação livre para mover/redimensionar. Também funciona
  **arrastar um arquivo de imagem para dentro da janela**.
  > Atenção: copiar só o *arquivo* no Explorer (Ctrl+C num .jpg) não
  > coloca a imagem na área de transferência — para colar assim, copie
  > a imagem em si (botão direito > Copiar imagem, Print Screen, ou
  > Ctrl+C dentro do Paint) ou arraste o arquivo para a janela.
- **Colar do Pinterest / navegador:** o "Copiar imagem" do Pinterest
  funciona no Chrome, Edge e Firefox. No Windows o programa lê a área
  de transferência direto da API do sistema (PNG, DIBV5 e DIB — o
  arboard sozinho desiste em alguns casos e nem olha o DIB do Firefox)
  e, se o bitmap falhar, baixa a imagem pela URL que o navegador deixa
  no HTML da área de transferência (`https://i.pinimg.com/...`).
  **Ctrl+V funciona** — o egui-winit engolia o atalho (transformava em
  evento de colar de texto e nunca entregava a tecla), então o app
  agora escuta os eventos de Copiar/Colar do próprio egui e, no
  Windows, lê o teclado direto para colar imagens.
- **Camadas arrastáveis:** arraste uma camada pela alça ⠿ para
  reordenar (uma linha magenta mostra onde ela vai cair). Passar o
  mouse nos modos de sobreposição mostra a **prévia ao vivo** na tela
  — clique para aplicar, feche o menu para voltar ao modo anterior.
- **Glitch Lab** cabe em qualquer tela: tem rolagem e seções
  recolhíveis (efeitos clássicos, distorções, glitch absurdo, só
  visual, dithering), com títulos neon.
- **Transformação livre (`Ctrl+T`):** caixa com 8 alças na camada ativa —
  arraste para mover, puxe os cantos/bordas para redimensionar,
  **segure `Shift` para manter a proporção**, `Enter` confirma,
  `Esc` cancela

## Novo arquivo — tamanho em px

`Arquivo → Novo...` (ou `Ctrl+N`) abre uma janela para definir o tamanho
**antes** de criar: largura e altura em pixels (16 a 3000 px cada), com
tamanhos prontos (640×480, 800×600, 1024×768, 1280×720, 1920×1080,
512×512, 256×256), **presets de capa de álbum** (Streaming 3000×3000,
Post 1080×1080, CD 1500×1500) e escolha da cor de fundo.

## Camadas

Painel à direita (e menu `Camadas`), igual ao do Photoshop:

- **Abas Camadas / Canais / Histórico / Ajustes:** Canais mostra RGB, Vermelho, Verde e Azul
  com miniatura — clicar num canal mostra só ele na tela (prévia;
  salvar e copiar continuam em RGB)
- **Filtro Tipo:** filtra a lista por Imagem, Ajuste, Texto, Forma ou
  Objeto inteligente (dropdown + ícones)
- Criar, duplicar, excluir, renomear, reordenar, mesclar com a
  de baixo e achatar a imagem; botões embaixo do painel (＋ Nova, ⧉, 🗑,
  ↑, ↓, Mesclar ↓, Achatar)
- **Arrastar para reordenar:** segure a alça ⠿ ou a miniatura e arraste
  — a linha neon mostra onde a camada vai cair
- **Miniatura em cada linha** + modo de sobreposição escrito na linha
  (quando não é Normal) + **prévia da camada ativa** embaixo do painel
- **Cadeado 🔒** trava a camada (não desenha nem move); Opacidade e
  Preenchimento em campos compactos
- **Camada fora da tela não corta:** arrastar uma camada para fora da
  prancheta com a ferramenta Mover e trazê-la de volta traz o conteúdo
  inteiro de volta (a camada guarda o deslocamento e cresce nas bordas)
- Mostrar/ocultar cada camada (👁), opacidade de 0 a 100%
- Tudo o que você desenha vai para a **camada ativa**; desfazer/refazer
  guarda o estado de todas as camadas

## Sobreposição — os 27 modos do Photoshop

No painel de camadas, no dropdown de modo da camada ativa (em cima do
painel), escolha o modo. São os mesmos nomes do menu do Photoshop:

Normal, Dissolver, Escurecer, Multiplicar, Subexpor cor, Subexpor linear,
Cor mais escura, Clarear, Tela, Superexpor cor, Superexpor linear,
Cor mais clara, Sobrepor, **Luz suave, Luz direta, Luz brilhante,
Luz linear, Luz do pino, Mistura sólida, Diferença, Exclusão, Subtrair,
Divisão, Matiz, Saturação, Cor, Luminosidade**.

Matiz / Saturação / Cor / Luminosidade usam conversão HSL de verdade
(o matiz vem de uma camada e a luminosidade da outra, como no Photoshop).
Dissolver é granulado e determinístico (não muda a cada repaint).

## ⚡ Glitch Lab (experimental, de propósito!)

Menu `Efeitos` ou `Efeitos → Abrir Glitch Lab...`. Tudo é aplicado na
camada ativa e pode ser desfeito com `Ctrl+Z`:

- **Clássicos:** RGB Shift (aberração cromática), Fatias / Tearing,
  Ruído / estática de TV, Scanlines, Onda, Blocos corrompidos,
  Pixel Sort, Inverter, Posterizar, Corromper (bit flip),
  Glitch aleatório e VHS (tudo junto)
- **Distorções famosas:** Pixelar, Redemoinho (swirl), Olho de peixe
  (fisheye), Ondulação (ripple), Caleidoscópio, Derreter (melt),
  Eco / Rastros, Aberração cromática radial
- **Glitch absurdo / bizarro:** DATAMOSH, Barras glitch, Embaralhar
  linhas, Ácido (hue shift), Matiz por linha, Trocar canais,
  Solarizar, Bordas (Sobel), Relevo (emboss), Meio-tom de jornal
- **Pincel Glitch:** desenha com cópias deslocadas em vermelho/ciano e
  corrompe pixels aleatórios por perto
- **Só visual (não grava na imagem):** scanlines sobre a tela e glitch
  ao vivo animado

> Bug corrigido: ao redimensionar com `Ctrl+T`, a imagem original
> ficava no fundo e a redimensionada aparecia por cima. Agora a
> transformação apaga a original e só fica a nova — com teste
> automático cobrindo isso.

## Dithering

No Glitch Lab, em "Dithering", ou no menu `Efeitos`:

- **Modos (15):** Floyd–Steinberg, Atkinson, Jarvis-Judice-Ninke,
  Stucki, Burkes, Sierra (3 fileiras, 2 fileiras e Lite), Bayer
  2×2, 4×4, 8×8 e 16×16, Ponto aglomerado, Ruído aleatório e Limiar
- **Paletas (14):** Cores (níveis), Cinza, Preto e branco (1-bit),
  Paleta XP, Game Boy, CGA, PICO-8, Commodore 64, ZX Spectrum,
  Sépia, Vaporwave, Matrix, Fogo e ANSI
- **Níveis de cor:** 2 a 8

## Como rodar

### 1. Instalar o Rust (só na primeira vez)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# feche e reabra o terminal, ou rode: source "$HOME/.cargo/env"
```

### 2. Rodar o Paint

```bash
cargo run --release
```

Na primeira vez ele baixa as dependências (pode levar alguns minutos).

### 3. Gerar o executável

```bash
cargo build --release
# o binário fica em: target/release/cybergrunge
# no Windows: target/release/cybergrunge.exe
```

> **No Linux** pode ser preciso instalar as bibliotecas de janela antes:
> ```bash
> sudo apt install libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
>   libxkbcommon-dev libssl-dev
> ```
> No Windows e no macOS não precisa de nada além do Rust.

## Atualização automática (v11)

Ao abrir o `.exe`, o cybergrunge verifica duas coisas:

1. **main.rs local:** se o `src/main.rs` perto do `.exe` foi modificado
   depois que esse `.exe` foi compilado, aparece o aviso "main.rs
   alterado" — o `.exe` aberto ainda é a versão antiga. Atualiza
   recompilando: `cargo build --release` e abrindo o novo
   `cybergrunge.exe` de `target/release`.
2. **GitHub:** baixa o arquivo `VERSION` do repositório
   (`victorikarocommits/cybergrunge`) numa thread, sem travar a
   abertura, junto com o `SHA256SUMS` (hashes dos artefatos
   publicados). Se a versão de lá for maior que a do `.exe`, aparece a
   janela "Atualização disponível" com o botão para baixar a nova
   versão — e o hash SHA256 esperado, para conferir o `.zip` baixado
   com o botão "Verificar .zip baixado..." antes de trocar o `.exe`.
   Se o `SHA256SUMS` não existir no repo, o aviso diz que não foi
   possível verificar a integridade. Dá pra repetir a checagem em
   **Ajuda > Verificar atualizações...**

   Para publicar uma versão nova no repo, suba juntos: `VERSION`,
   `SHA256SUMS` (com o hash do `.zip` da versão) e o código-fonte.

Limite honesto: no Windows o `.exe` não consegue se substituir
sozinho enquanto está rodando (o arquivo fica travado), então a
atualização é aviso + download, não troca automática. E o
`VERSION` do GitHub só é lido sem login se o repositório for
público.

**Quando mudar o código, suba a versão junto:** mude a constante
`APP_VERSION` no `main.rs` e o número no arquivo `VERSION` na raiz
— o teste `app_version_matches_version_file` quebra se divergirem.
Depois gere o `SHA256SUMS` com o hash do zip da versão
(`sha256sum cybergrunge-v11-windows.zip`).

## Atalhos

Os atalhos são **customizáveis** em `Editar > Atalhos de teclado...` —
clique num atalho e pressione a nova combinação. A lista abaixo é o
padrão (igual ao da v10) e fica salva em `cybergrunge-config.json` ao
lado do executável.

| Atalho | Ação |
|---|---|
| `Ctrl+N` | Novo desenho (define o tamanho em px) |
| `Ctrl+O` | Abrir imagem |
| `Ctrl+S` | Salvar |
| `Ctrl+Z` | Desfazer |
| `Ctrl+Y` | Refazer |
| `Ctrl + scroll` | Zoom (25% a 800%) |
| `Ctrl+C` | Copiar imagem (ou seleção) |
| `Ctrl+V` | Colar imagem da área de transferência |
| `Ctrl+T` | Transformação livre (mover / redimensionar) |
| `Shift` (no Ctrl+T) | Manter a proporção ao redimensionar |
| `Enter` / `Esc` (no Ctrl+T) | Confirmar / cancelar a transformação |
| `Ctrl+L` | Níveis |
| `Ctrl+M` | Curvas |
| `Ctrl+U` | Matiz/saturação |
| `Ctrl+B` | Equilíbrio de cores |
| `Ctrl+I` | Inverter cores |
| `Ctrl+Shift+U` | Dessaturar |
| `Alt+clique` (Carimbo) | Define a origem do carimbo |

## Estrutura

```
mspaint-xp-rust/
├── Cargo.toml   # dependências: eframe, egui, image, rfd, arboard, windows-sys
├── Cargo.lock
├── README.md
├── VERSION      # versão do app (tem que andar junto com APP_VERSION)
├── SHA256SUMS   # hashes dos artefatos publicados (p/ a verificação de update)
└── src/
    ├── main.rs       # PaintApp (struct, lógica) + main() + testes
    ├── ui.rs         # impl eframe::App: menus, painéis e diálogos
    ├── blend.rs      # 27 modos de sobreposição + HSL
    ├── dithering.rs  # 15 modos + 14 paletas de dithering
    ├── tools.rs      # ferramentas, gradiente, formas, texto
    ├── adjustments.rs# ajustes do menu Photoshop
    ├── layers.rs     # Layer + LayerKind
    ├── versions.rs   # controle de versões + formato .cgr
    ├── update.rs     # checagem de atualização + SHA-256
    ├── clipboard.rs  # área de transferência (incl. API do Windows)
    ├── config.rs     # config persistente (tema, atalhos, layout)
    ├── shortcuts.rs  # atalhos customizáveis
    └── themes.rs     # temas da UI
```

> **Importante no Windows:** o projeto precisa do `Cargo.toml` junto
> com **todos os arquivos `src/*.rs`** — sem eles, falta o `arboard`
> (colar do Pinterest) e o `windows-sys` e o build quebra com `E0433`.
> Copie a pasta `src/` inteira. O zip `cybergrunge-v11-windows.zip`
> já vem com tudo.

Feito para o Victor — divirta-se desenhando. 🖌️
