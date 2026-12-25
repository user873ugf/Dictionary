# Prova de conceito no Hyprland (etapa 1)

Duas peças pequenas, separadas do app, para decidir se o corretor no PC inteiro
vai funcionar no Arch com Hyprland:

- **`leitor/`** lê o campo de texto em foco pela acessibilidade do Linux
  (AT-SPI) e mostra no terminal onde está cada palavra.
- **`plugin/`** é um plugin do Hyprland que desenha sublinhados como parte da
  janela do outro programa.

**Critério para seguir:** posições certas em pelo menos Brave e Obsidian, e o
sublinhado preso à janela ao arrastar, redimensionar e animar.

## Segurança

O leitor não captura teclas: o texto vem do próprio programa, fica só na
memória e aparece só no terminal. Campos de senha, campos com nome de cartão ou
código, terminais e gerenciadores de senha são recusados antes de o texto ser
pedido. Mesmo assim, use textos de teste, sem dados pessoais.

Um erro no plugin pode derrubar a sessão gráfica. **Teste na VM** e salve antes
o que estiver aberto.

## Preparar (Arch)

```sh
sudo pacman -S --needed base-devel git rust hyprland
git clone https://github.com/user873ugf/dictionary
cd dictionary/prova-linux
```

## 1. Leitor

```sh
cd leitor
cargo run --release
```

Deixe o leitor aberto e **só depois** abra o programa a testar: a
acessibilidade só fica ligada enquanto ele roda, e o Chromium a consulta ao
abrir. Brave, Discord, Obsidian e outros feitos em Chromium ou Electron
precisam também desta opção (feche o programa por completo antes):

```sh
brave --force-renderer-accessibility
```

Clique num campo, escreva uma frase e veja a linha do programa no terminal. O
bom resultado é "N palavras, N com posição dentro do campo".

## 2. Plugin com o sublinhado fixo

```sh
cd plugin
make
hyprctl plugin load "$PWD/dicionario-marcas.so"
```

Três sublinhados fixos na janela ativa, 3 segundos depois (dá tempo de clicar
em outra janela):

```sh
sleep 3; hyprctl dicionario fixo
```

Arraste, redimensione e troque de área de trabalho: eles têm de andar colados na
janela. Outros comandos:

| Comando | O que faz |
| --- | --- |
| `hyprctl dicionario limpar` | apaga as marcas |
| `hyprctl dicionario estado` | mostra as janelas marcadas |
| `hyprctl plugin unload "$PWD/dicionario-marcas.so"` | desliga o plugin |

O plugin só vale para a versão do Hyprland em que foi compilado. Depois de
atualizar o Hyprland e entrar de novo, rode `make clean` e `make`.

## 3. Os dois juntos

Com o plugin carregado, o leitor sublinha cada palavra que leu. É o teste mais
direto de posição: a linha tem de cair embaixo da palavra.

```sh
cd leitor
cargo run --release -- --marcar
```

## O que já foi medido

**Critério atingido em 2026-12-25**, na VM do usuário (VMware, Arch, Hyprland
0.57.2):

| Programa | Resultado |
| --- | --- |
| Brave, campo de página | 8 de 8 palavras com posição, em 11 ms; marcas no lugar, inclusive ao mover a janela |
| Brave, barra de endereço | lê o texto, mas o navegador não informa as posições (igual no Chromium) |
| Obsidian 1.16.2 | todas as palavras com posição, em 69 ms; marcas no lugar em toda a nota |
| Discord | "funcionou da mesma forma", pelo relato do usuário |

Telegram, Claude, Notion, Anki e Zoom não foram testados. Ressalva do usuário:
ao redimensionar na horizontal, o resultado é aceitável, mas não tão bom quanto
ao mover.

No mesmo dia, fora da VM do usuário:

| Programa | Onde | Resultado |
| --- | --- | --- |
| GNOME Text Editor 51 (GTK 4) | Hyprland 0.57.2 numa VM QEMU sem placa de vídeo | 13 de 13 palavras sublinhadas no lugar |
| Chromium 159, campo comum e editor rico | Sway sem tela | 7 de 7 e 18 de 18; o campo confere com a captura de tela |
| Chromium 159, editor rico com links e lista | Sway sem tela | 22 de 22, sem repetir |
| Chromium 159, campo de senha | Sway sem tela | recusado |

Nos quadros capturados ao mover, encolher e aumentar a janela (com animação), a
distância entre a marca e a janela não mudou nem um pixel.

O que o teste ensinou, para as etapas 4 e 5:

- **Chromium:** sem `--force-renderer-accessibility`, não informou o texto. As
  posições de texto só estão certas em coordenadas de "tela"; em coordenadas de
  "janela", ele conta do canto da página. A janela informada tem 10 px
  invisíveis de cada lado, que o Hyprland não conta.
- **Texto com links (Obsidian):** o Chromium lista como filhos também os
  pedaços de texto que já estão no parágrafo. O leitor segue só os filhos
  indicados por `Hypertext`, senão repete palavras. As palavras de um link saem
  depois das do parágrafo; a etapa 4 precisa juntá-las na ordem de leitura.
- **Mudar a largura:** o texto pode quebrar em outras linhas, e as marcas ficam
  no lugar antigo até a próxima leitura (até uns 0,4 s). A etapa 5 precisa
  tratar isso, por exemplo escondendo as marcas até reler.
- **GTK 4:** só responde em coordenadas de "janela", e o retângulo de um trecho
  vem com a largura do primeiro caractere. O leitor completa com o último.
- **Animação de tamanho:** o Hyprland não estica o conteúdo ao encolher a
  janela. Só estica quando ela cresce antes de o programa redesenhar, e a marca
  segue a mesma regra.
- **Tela cheia de verdade:** pelo código, o Hyprland não desenha decorações
  nesse modo, então as marcas somem. Janela maximizada não tem esse limite.
