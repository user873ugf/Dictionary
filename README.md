# Dicionário

Dicionário (PT→PT, EN→EN, EN→PT) e tradutor 100% offline para Arch Linux com
Hyprland. Fica na bandeja do sistema e é chamado por atalho sobre o texto
selecionado. Feito com Rust, Tauri 2 e Svelte 5 + TypeScript.

> Só Arch Linux é suportado. A última versão que roda no Windows está no commit
> [`d99633d`](https://github.com/user873ugf/dictionary/tree/d99633db47d88df3c162c296e9423310871250e3).

> Estado atual: **fase 6 (interface completa)**. O app fica na
> bandeja, pode iniciar com o sistema e tem três atalhos globais
> configuráveis. Ao apertar um deles, lê o texto selecionado em qualquer
> programa e, se for uma palavra ou expressão curta, mostra o verbete num
> popup perto do cursor ("went" abre "go", "fizeram" abre "fazer"). No
> atalho de tradução, uma palavra inglesa abre o verbete bilíngue no estilo
> do DeepL ("anything" → pronome: nada, qualquer coisa, algo, com frases de
> exemplo). O `builder` gera `en.sqlite` e `pt.sqlite` a partir do
> Wiktionary e `en-pt.sqlite` a partir deles e dos corpora do Tatoeba e do
> OPUS. Frases selecionadas são traduzidas offline (inglês↔português) pelos
> modelos OPUS-MT em int8 rodando na CPU com o CTranslate2, em cerca de
> 0,2 a 0,5 s. A janela principal tem busca, histórico, favoritos,
> configurações e uma página "Sobre"; o popup tem as abas Tradução e
> Dicionário e toca a pronúncia.

## Uso

- `Ctrl+Alt+G`: corrigir o texto selecionado (corretor offline, veja abaixo). O popup mostra os
  erros sublinhados com as sugestões; "Abrir em Corrigir" leva o texto para a aba Corrigir.
- `Ctrl+Alt+T`: traduzir o texto selecionado. Palavras e expressões curtas abrem o verbete
  bilíngue; frases vão para o tradutor, que detecta se o texto está em inglês ou em português
  (o botão ⇄ traduz no sentido contrário). `Ctrl+Alt+D`: abrir no dicionário.
  Os três podem ser trocados em **Configurações**, que avisa quando outro atalho do Hyprland já usa
  as mesmas teclas. O app registra os atalhos no Hyprland que está rodando, sem mexer no seu
  `hyprland.lua`, e registra de novo quando a configuração é recarregada.
- Para usar um atalho seu, os mesmos três comandos existem no terminal: `dicionario --traduzir`,
  `dicionario --dicionario` e `dicionario --corrigir` agem sobre o texto selecionado.
- O popup tem duas abas: **Tradução** (verbete bilíngue ou tradutor) e **Dicionário** (definições;
  numa frase, as palavras dela para consultar uma a uma). O atalho de tradução abre na primeira e o
  do dicionário na segunda. Dá para digitar outra consulta na caixa do topo.
  Teclas no popup: `Ctrl+1`/`Ctrl+2` trocam de aba, `Ctrl+P` toca a pronúncia, `Ctrl+D` guarda
  nos favoritos, `Ctrl+L` vai para a caixa, `Alt+←` volta, `Ctrl+O` abre na janela principal e
  `Esc` fecha.
- Aba **Traduzir** (na janela principal, abaixo de Buscar): escreva ou cole um texto, ou solte um
  arquivo `.txt`, `.docx` ou `.pdf` (ou use **Abrir arquivo…**). A tradução aparece ao lado; o
  idioma é detectado e o `⇄` inverte o sentido (com um texto digitado, a tradução passa para a
  esquerda, como no DeepL). Textos longos são traduzidos em partes, com o progresso e um botão
  **Parar**; **Salvar .txt** grava a tradução na pasta Downloads. PDF digitalizado (só imagem) não
  tem texto para ler. Esta aba não tem atalho.
- Aba **Raio-X**: cole, escreva ou abra um texto e veja a classe e a função sintática de cada palavra,
  com a explicação ao clicar (veja [Raio-X](#raio-x)).
- No verbete de um verbo, **Conjugação** abre as tabelas de todos os tempos (português: indicativo,
  subjuntivo, imperativo e infinitivo pessoal; inglês: tempos simples e compostos com os
  auxiliares). No inglês, os sinônimos vêm também do Open English WordNet, agrupados por sentido.
- A pronúncia gravada vem do Wikimedia Commons: na primeira vez o áudio é baixado (precisa de
  internet) e fica no cache do app (`~/.cache/io.github.user873ugf.dicionario/audio`); depois toca offline. Sem gravação, o app
  usa a voz do sistema (`speech-dispatcher` com o `espeak-ng`).
- O histórico fica em `history.sqlite` na pasta de dados do app e guarda as buscas no dicionário, as
  traduções e os erros apontados pelo corretor (o `history.json` antigo é importado na primeira vez).
  Em **Histórico** dá para filtrar por tipo, e a subpágina **Estatísticas** mostra as palavras mais
  buscadas, a classe gramatical delas, as traduções mais frequentes e os erros mais comuns por tipo,
  com a evolução por dia ou semana. Limpar o histórico também zera as estatísticas. Pode ser
  desligado em **Configurações**. Os favoritos ficam em `favorites.json`.
- **Flashcards**: em **Estatísticas**, o botão **Exportar** monta cartões com as palavras buscadas,
  as traduções, os favoritos e os erros do corretor do período escolhido (dá para exigir um número
  mínimo de ocorrências). O verso vem do dicionário: tradução por classe gramatical para palavras em
  inglês, definições para português, a tradução guardada para frases e, nos erros, a correção e a
  regra. A prévia deixa desmarcar cartões; depois, **Salvar CSV** grava na pasta Downloads um arquivo
  com as colunas Frente, Verso, Exemplo, Classe e Etiquetas. Com **Formato do Anki** ligado, o arquivo
  começa com os cabeçalhos do Anki 2.1.54+ (`#separator`, `#html`, `#deck`, `#columns`,
  `#tags column`): no Anki, **Arquivo › Importar**, escolha o tipo de nota (Básico usa Frente e
  Verso; as outras colunas podem ser ligadas a campos ou ignoradas). Desligado, sai um CSV comum para
  outros apps. Os cartões não ficam guardados no app: os flashcards são feitos no Anki (ou em outro
  app) a partir do CSV.
- Fechar a janela só a esconde; o app continua na bandeja. Para sair, use o
  menu do ícone da bandeja.
- O texto selecionado vem da seleção primária do Wayland, sem precisar copiar.
- **Iniciar com o sistema** (em **Configurações**) cria o serviço `dicionario.service` no systemd do
  seu usuário. Ele espera o Hyprland abrir e deixa o app na bandeja. O ícone da bandeja aparece na
  sua barra (Waybar, por exemplo), se ela tiver o módulo de bandeja.
- **Menu de programas e barras de tarefas**: ao abrir, o app cria (ou atualiza) o atalho
  `~/.local/share/applications/dicionario.desktop` e põe o ícone em `~/.local/share/icons/hicolor`.
  É por eles que as barras acham o ícone da janela. No `npm run tauri dev` o atalho fica fora do menu.
- As configurações ficam em `~/.config/io.github.user873ugf.dicionario/settings.json` e os
  dados (histórico, favoritos, dicionário pessoal, dicionários e modelos) em
  `~/.local/share/io.github.user873ugf.dicionario`.

## Estrutura

```
Cargo.toml              # workspace Rust
package.json            # interface (Svelte + Vite)
src/                    # interface
src-tauri/              # app Tauri: bandeja, atalhos, popup, configurações
crates/
  dict-core/            # idiomas, normalização de consultas e busca nos pacotes
  translate-core/       # tradutor: ct2rs (CTranslate2) + OPUS-MT, detecção de idioma, frases
  selection/            # captura do texto selecionado (seleção primária)
  doc-text/             # texto de arquivos .txt, .docx e .pdf para a aba Traduzir
  history-core/         # histórico unificado (SQLite) e estatísticas
  flashcards-core/      # flashcards do histórico e CSV para o Anki
  mcp-core/             # servidor MCP: protocolo, ferramentas e ponte stdio → app
  grammar-core/         # corretor: LanguageTool local, verificação frase por frase
  syntax-core/          # análise morfológica e sintática da aba Raio-X e os nomes da nossa gramática
  lang-detect/          # idioma de cada frase (Lingua, offline) para o corretor
  focus-text/           # leitura do campo em foco pela acessibilidade (AT-SPI) e o que nunca é lido
  hypr/                 # conversa com o Hyprland: janelas, monitores, atalhos, eventos e plugins
plugin-hyprland/        # plugin em C++ que desenha as marcas dentro das janelas
builder/                # CLI que gera os pacotes .sqlite (fase 2)
data/                   # dumps e pacotes gerados (fora do Git)
docs/                   # decisões e arquitetura
.github/workflows/      # CI
```

## Preparação (Arch Linux, uma vez)

```sh
sudo pacman -Syu --needed base-devel git cmake rust nodejs npm python webkit2gtk-4.1 libayatana-appindicator librsvg \
  hyprland gtk-layer-shell gst-plugins-base gst-plugins-good speech-dispatcher espeak-ng
```

O `base-devel` e o `hyprland` também são usados com o app pronto: é com eles que o app compila o
plugin das marcas para a sua versão do Hyprland.

O CMake compila o CTranslate2 do tradutor; a primeira compilação leva alguns minutos a mais. O
Python só é usado uma vez, para converter os modelos de tradução.

### Trazer os dados do Windows

No Windows, tudo fica em `%APPDATA%\io.github.user873ugf.dicionario`. Com o app fechado nos dois lados:

- `settings.json` vai para `~/.config/io.github.user873ugf.dicionario/`;
- `history.sqlite`, `favorites.json`, `grammar.json` e, se houver, os dicionários (`*.sqlite`,
  `*.fst`) e a pasta `models` vão para `~/.local/share/io.github.user873ugf.dicionario/`;
- a pasta `languagetool` não: o Java dela é do Windows. Baixe o corretor de novo na aba Corrigir.

## Comandos

```sh
npm install              # dependências da interface e a CLI do Tauri
npm run tauri dev        # abre o app em modo de desenvolvimento
cargo test --workspace   # testes do Rust (ou só `cargo test` na raiz)
npm test                 # testes da interface (Vitest)
npm run check            # checagem de tipos do Svelte/TS
cargo run -p builder -- list   # lista os pacotes de dados previstos
```

## Dados dos dicionários (fase 2)

O `builder` baixa os dumps do Wiktionary já extraídos pelo
[wiktextract](https://github.com/tatuylonen/wiktextract) no
[kaikki.org](https://kaikki.org/) e gera um SQLite por idioma em `data/`
(fora do Git). Use sempre `--release`: em modo debug a geração fica muitas
vezes mais lenta.

```sh
cargo run -p builder --release -- build all       # baixa (se faltar) e gera en.sqlite, pt.sqlite e en-pt.sqlite
cargo run -p builder --release -- build pt        # só um idioma
cargo run -p builder --release -- validate all    # confere os pacotes com palavras conhecidas
cargo test -p builder --release -- --ignored      # os mesmos testes, pelo cargo test
```

| Pacote | Download | Fonte |
| --- | --- | --- |
| `pt.sqlite` | ~38 MB | edição portuguesa inteira, filtrada para português |
| `en.sqlite` | ~535 MB | arquivo só de inglês da edição inglesa |

Os dumps ficam em `data/downloads/` e não são baixados de novo se o tamanho
bater com o do servidor (`--force` baixa de novo). O kaikki avisa que o
arquivo só de inglês vai ser removido; quando isso acontecer, o `builder`
passa sozinho para o dump da edição inglesa inteira (~3,1 GB), mais lento
de baixar e de filtrar. `--input <arquivo>` gera a partir de um JSONL local.

O que entra em cada pacote: verbetes (palavra + classe gramatical, com
etimologia), acepções, até 3 exemplos por acepção (frases de uso antes de
citações), flexões apontando para o lema ("went" → "go", "fizeram" →
"fazer"), pronúncias (IPA e URL do áudio no Wikimedia Commons), traduções
para os outros idiomas do app, sinônimos e antônimos, e um índice FTS5 sobre
definições e exemplos. Nomes próprios e símbolos ficam de fora. O esquema está
documentado em `crates/dict-core/src/schema.rs`.


### Conjugação e sinônimos

O `build` grava também a conjugação completa de cada verbo (tabela `verb_forms`) e, no inglês,
os sinônimos do [Open English WordNet](https://en-word.net/) (CC BY 4.0, ~12 MB baixados do
GitHub) na tabela `thesaurus`. Para acrescentar isso a pacotes gerados antes, sem gerar tudo de
novo (relê o dump já baixado em `data/downloads`):

```sh
cargo run -p builder --release -- upgrade all
```

Pacotes antigos continuam funcionando: sem essas tabelas, o verbete mostra a conjugação com as
formas que houver e avisa que pode faltar alguma.

## Dicionário inglês→português (fase 4)

`en-pt.sqlite` junta as traduções do Wiktionary (as tabelas de tradução da
edição inglesa e, no sentido inverso, as traduções para o inglês da edição
portuguesa) e as ordena pela frequência com que palavra e tradução aparecem
juntas em frases traduzidas. As mesmas frases viram os exemplos. Precisa do
`en.sqlite` e do `pt.sqlite` já gerados.

```sh
cargo run -p builder --release -- build en-pt               # baixa os corpora (se faltar) e gera en-pt.sqlite
cargo run -p builder --release -- build en-pt --no-opus     # só com o Tatoeba: download pequeno, ordem menos confiável
cargo run -p builder --release -- lookup anything went      # mostra as traduções com a frequência e um exemplo
cargo run -p builder --release -- validate en-pt
```

| Corpus | Download | Para quê |
| --- | --- | --- |
| [Tatoeba](https://tatoeba.org/) (frases em inglês e português e os vínculos entre elas) | algumas dezenas de MB | exemplos curtos e revisados, usados primeiro |
| [OPUS](https://opus.nlpl.eu/) OpenSubtitles v2018 en-pt | grande (o tamanho aparece ao baixar) | frequência das traduções no uso do dia a dia e mais exemplos |

Uma palavra conta pelas flexões nos dois lados ("went" conta para "go",
"foi" para "ir"). As traduções que nunca aparecem nos corpora ficam no fim,
na ordem do Wiktionary. Licenças: Wiktionary CC BY-SA 4.0, Tatoeba CC BY
2.0 FR, OpenSubtitles conforme o OPUS.

## Busca (fase 3)

O `dict-core` consulta os pacotes: verbete exato, flexão para o lema pela
tabela `forms` ("went" → "go", "fizeram" → "fazer"), a mesma palavra com
acentos quando nada é achado ("voce" → "você"), "você quis dizer" para erros
de digitação e autocompletar (índice de palavras em `fst`, com autômato de
Levenshtein) e busca de texto completo nas definições (FTS5).

O índice de palavras é gerado na primeira abertura de cada pacote (alguns
segundos para o inglês) e gravado ao lado dele (`en.words.fst`,
`en.folded.fst`); o `builder build` já o gera junto.

O app procura os pacotes (`en.sqlite`, `pt.sqlite`, `en-pt.sqlite`), nesta ordem, em `DICIONARIO_DATA_DIR` (se
definida), na pasta de dados do app (`~/.local/share/io.github.user873ugf.dicionario`) e, no `npm run tauri dev`, na pasta `data/` do repositório.

Para testar a busca no terminal, com o tempo de cada consulta:

```sh
cargo run -p builder --release -- lookup went fizeram voce recieve
cargo run -p builder --release -- complete go faz
cargo run -p builder --release -- search "small rodent" moradia
cargo test -p builder --release --test search -- --ignored --nocapture   # "went" → "go" etc. em menos de 50 ms
```

## Tradutor (fase 5)

O `translate-core` traduz frases com o [CTranslate2](https://github.com/OpenNMT/CTranslate2)
pelo crate [`ct2rs`](https://crates.io/crates/ct2rs), com os modelos
[OPUS-MT](https://github.com/Helsinki-NLP/Opus-MT) (CC BY 4.0) quantizados em int8. Roda só
na CPU, com o [Ruy](https://github.com/google/ruy) para as contas int8,
sem MKL nem placa de vídeo.

| Pasta | Modelo | Tamanho |
| --- | --- | --- |
| `models/opus-mt-en-pt` | [opus-mt-tc-big-en-pt](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-en-pt), com o token `>>pob<<` (português do Brasil) | ~230 MB |
| `models/opus-mt-pt-en` | [opus-mt-ROMANCE-en](https://huggingface.co/Helsinki-NLP/opus-mt-ROMANCE-en) | ~80 MB |

Para baixar e converter os dois modelos para `data/models` (cria um ambiente Python só para
isso em `data/downloads/conversor-modelos`; leva alguns minutos na primeira vez):

```sh
cargo run -p builder --release -- models
```

Para testar no terminal, com o tempo de cada tradução:

```sh
cargo run -p translate-core --release --example translate -- "I went home after the party." "Eles fizeram tudo o que podiam."
cargo test -p translate-core --release -- --ignored --nocapture   # cada frase em até 2 s
```

O app procura a pasta `models` nas mesmas pastas dos dicionários (`DICIONARIO_DATA_DIR`, a pasta
de dados do app e, no `npm run tauri dev`, a `data/` do repositório) e abre os modelos numa
thread ao iniciar. O texto é dividido em frases, traduzidas em lote, e as quebras de linha são
mantidas. O sentido da tradução vem de uma detecção simples de idioma (palavras frequentes e
acentos): texto em português vai para o inglês, o resto vai para o português. Com os dois
modelos carregados o app usa cerca de 400 MB de memória a mais.

## Corretor de texto (função 3)

A aba **Corrigir** e o atalho `Ctrl+Alt+G` usam o [LanguageTool](https://languagetool.org/)
6.6 (LGPL 2.1), que roda como um servidor local em Java, só em `127.0.0.1` e sem internet. Ele
cobre português e inglês e mais de 20 outros idiomas, com o idioma detectado sozinho ou escolhido
na aba. Os erros vêm separados por tipo, cada um com uma cor e um filtro: ortografia,
gramática (concordância, regência, crase, conjugação, artigos), pontuação, tipografia
(espaços, aspas, maiúsculas), confusões (mas/mais, there/their) e estilo (repetição,
redundância). Ao corrigir inglês, o app avisa o LanguageTool de que você fala português, o que
liga as regras de falsos amigos.

- Clicar numa sugestão aplica a correção; "Aplicar todas" aplica a primeira de cada erro mostrado.
- "Ver no dicionário" abre a palavra marcada (ou a sugestão) na busca.
- "Adicionar ao dicionário pessoal" e "Desligar regra" valem para as próximas verificações; a
  lista fica em `grammar.json` na pasta de dados do app e pode ser editada na aba.
- Cada erro das verificações entra uma vez no histórico (tipo correção), com a sugestão aceita.
  A aba mostra o histórico de erros, e eles aparecem nas Estatísticas.
- Em **Configurações**: abrir o corretor junto com o app, modo rigoroso (mais regras de estilo),
  as variantes usadas na detecção (pt-BR/pt-PT, en-US/en-GB…) e os idiomas em que você escreve.

### Vários idiomas no mesmo texto

Com "Detectar idioma", o app não manda o texto inteiro num idioma só: ele divide o texto em frases
e descobre o idioma de cada uma com o [Lingua](https://github.com/pemistahl/lingua-rs) (Apache 2.0),
que roda offline com os modelos dentro do executável, escolhendo só entre os idiomas ligados em
**Configurações** (português e inglês por padrão; também espanhol, francês, alemão e italiano).
Cada trecho vai ao LanguageTool no seu idioma, então "Ontem fui ao mercado. I bought some apples."
é corrigido metade em português e metade em inglês.

- Frases com menos de 3 palavras ou 12 letras ("Ok!", "Valeu", "Tudo bem?") são curtas demais para
  o detector: seguem o idioma das frases vizinhas, a não ser que o detector tenha certeza (90%) de
  que são de outro idioma, como "See you!" num texto em português; aí não são verificadas.
- Frases longas sem um idioma claro (60% português, 40% inglês) também seguem as vizinhas.
- Sem vizinhas (o texto todo é uma frase curta), a aba Corrigir e o atalho usam o idioma mais
  provável, porque a verificação foi pedida. O corretor que acompanha a digitação (fase 8B) não
  aponta nada nesses casos.
- Uma palavra marcada como erro de ortografia que existe no dicionário de outro idioma ligado
  ("deploy", "feedback" num texto em português; "saudade" num texto em inglês) não conta como erro.
  Se ela só estiver sem acento ("nao", "voce"), continua marcada. Os dicionários são o `pt.sqlite` e
  o `en.sqlite`; os outros idiomas não têm essa conferência.
- A aba Corrigir mostra o idioma de cada frase, o motivo (detectado, pelas vizinhas, curta demais)
  e a confiança do detector, para conferir. Escolher um idioma no seletor desliga a detecção.

Para ver o que o detector decide, sem abrir o app:

```sh
cargo run -p lang-detect --example probe -- "Valeu! Can you send me the file?"
```

O pacote é opcional (~310 MB): o botão "Baixar o corretor" da aba Corrigir baixa o LanguageTool e
um Java só para ele (Eclipse Temurin 21, conferido pelo SHA-256 do Adoptium) para
`languagetool/` na pasta de dados do app. Pelo terminal, para `data/languagetool`:

```sh
cargo run -p builder --release -- languagetool            # com o Java
cargo run -p builder --release -- languagetool --no-java  # usa o Java do sistema (17 ou mais novo)
cargo test -p grammar-core --release -- --ignored --nocapture   # testa com o servidor de verdade
```

Com o corretor aberto, o app usa de 500 MB a 1 GB de memória a mais (o Java fica limitado a 1 GB).
A primeira verificação de cada idioma carrega as regras; o app faz isso ao abrir o corretor.
O Java fecha junto com o app.

### Corretor no PC inteiro

Escreva em qualquer programa e pare por meio segundo: os erros aparecem marcados na própria janela,
com uma cor por tipo, e um selo no canto do campo conta quantos são. Se o texto chega até o selo, ele
passa para cima do campo. Clicar numa palavra marcada (ou no selo) abre um balão com a explicação; clicar numa correção a copia. O app não altera o texto dos
outros programas.

Para ligar: na aba **Corrigir**, clique em **Baixar e ligar no PC inteiro**. Se o corretor já foi
baixado, clique em **Ligar** no painel "Corretor no PC inteiro" (ou use
**Configurações › Corretor no PC inteiro**). Na primeira vez, o app compila o plugin que
desenha as marcas, o que leva cerca de um minuto; depois disso, só quando o Hyprland muda de versão. O painel mostra em qual programa o corretor está e, se um campo não for lido, por quê.

**Brave, Discord, Obsidian, Claude e outros feitos em Chromium** só informam o texto quando são
abertos com a opção `--force-renderer-accessibility`. Clique em **Ligar nos programas web**, no
painel do corretor ou em Configurações, e depois feche e abra cada programa. O app põe a opção nos
atalhos do menu, em cópias em `~/.local/share/applications`; **Desligar** apaga as cópias. Ele também
cuida dos programas instalados depois. Os da lista de excluídos ficam de fora.

O botão não alcança os programas em Flatpak nem os abertos pelo terminal ou por um atalho do Hyprland.
Nesses casos, ponha a opção no comando:

```sh
brave --force-renderer-accessibility
```

- **Segurança:** não é um registro de teclas: o texto vem da acessibilidade, não do teclado. Campos
  de senha, campos cujo nome indica cartão, CVV, código, PIN, token ou CPF, os apps da lista de
  excluídos (o Bitwarden e outros gerenciadores de senha, terminais) e as janelas do próprio
  Dicionário nunca são lidos. O texto fica só na memória; o histórico recebe só o erro.
- **Verificação:** cada frase é corrigida no seu idioma, no modo estrito, quando o texto para de
  mudar por 0,5 s. A palavra que você ainda está digitando não é marcada nem gravada.
- **Aparência das marcas:** cor, linha, espessura, opacidade e fundo por tipo de erro, em
  **Configurações**.
- **Aparência do selo:** cor, fundo, formato, tamanho, opacidade, conteúdo (número e palavra, só o
  número ou só a bolinha) e lugar, também em **Configurações**. Dá para escondê-lo.
- **Pausar corretor global**, no menu da bandeja, para tudo na hora e apaga as marcas.
- **Limites:** em tela cheia de verdade o Hyprland não desenha as marcas (janela maximizada não tem
  esse limite). A barra de endereço do Brave informa o texto, mas não a posição das palavras. O app
  a calcula com a fonte da interface do sistema; se o texto passa do tamanho da barra, só o selo
  aparece. Endereços de páginas não são corrigidos.
- **Se o Hyprland fechar logo depois de carregar o plugin**, o app não tenta de novo sozinho: o
  painel mostra o aviso e o botão **Tentar de novo**.

## Raio-X

A aba **Raio-X** mostra o que cada palavra é e o que ela faz na frase, em português e em inglês, com
as mesmas marcas do corretor. São duas camadas, uma de cada vez:

- **Classes**: substantivo, artigo, adjetivo, numeral, pronome, verbo, advérbio, preposição,
  conjunção, interjeição.
- **Funções**: sujeito, verbo, objetos, predicativos, adjuntos, complemento nominal, agente da passiva,
  aposto, vocativo. Com **Marcar o termo inteiro**, "O menino" aparece todo como sujeito; sem ela,
  cada palavra mostra a função dela ("O" é adjunto adnominal).

Clicar numa palavra abre a explicação: tipo da classe, gênero, número, tempo e modo, a função e a que
palavra ela se liga, a transitividade do verbo, o sujeito oculto e o tipo da oração. Contrações como
"da" mostram as duas partes. A linha tracejada avisa que o analisador não tem certeza ou que só o
sentido decide. **Corrigir** troca a classe ou a função; a correção fica em `raio-x.json` na pasta de
dados do app e volta quando a mesma frase aparece.

Cada idioma é um pacote opcional que a própria aba baixa. São 1,1 GB de download, que o app reduz
enquanto baixa: ficam cerca de 290 MB no disco, em `raio-x/` na pasta de dados. Se a conexão cair, o
download continua de onde parou. Depois disso tudo roda offline, a cerca de 0,3 s por frase. Cada
idioma usa uns 350 MB de memória e sai dela depois de 5 minutos sem uso.

Os modelos são os do [COMBO-NLP](https://huggingface.co/clarin-pl) (CLARIN-PL), treinados nos corpora
Porttinari (CC BY 4.0) e English Web Treebank (CC BY-SA 4.0). Nas primeiras 500 frases de teste de
cada corpus, com as palavras já separadas, a classe saiu certa em 99,6% das palavras em português e
98,6% em inglês; a ligação com a função, em 96,3% e 93,2%. Esses números são das etiquetas do modelo.
A tradução delas para a gramática brasileira foi conferida só em frases escolhidas. O que o modelo não
distingue (objeto indireto e adjunto adverbial, por exemplo) vem de listas de regência.

Para testar pelo terminal, sem abrir o app:

```sh
echo "O menino comprou um livro." |
  cargo run --release -p syntax-core --example analisar -- pt /tmp/raio-x
```

## Claude e outros assistentes (MCP)

O app tem um servidor [MCP](https://modelcontextprotocol.io/) local. Com ele ligado, o Claude
Desktop (e o Claude Code, o ChatGPT desktop, o Gemini CLI e outros clientes MCP) enxerga as
funções do dicionário como ferramentas. Dá para pedir, por exemplo: "pega os 30 erros que mais
cometi este mês e cria flashcards com a regra e um exemplo". O assistente lê os erros, escreve os
cartões e grava o CSV para importar no Anki. Nada de flashcards fica guardado no app.

**Ferramentas.** Leitura: `estado_do_app`, `buscar_historico`, `estatisticas`,
`erros_do_corretor`, `listar_favoritos`, `consultar_verbete`, `traduzir_palavra`,
`conjugar_verbo`, `traduzir_texto`, `corrigir_texto` e `gerar_cartoes` (prévia, não salva).
Escrita: `salvar_favorito` e `exportar_csv` (grava na pasta Downloads o CSV dos cartões do
histórico, com os mesmos filtros de `gerar_cartoes`, ou dos cartões que o assistente escreveu). As
consultas feitas pelo
assistente não entram no histórico nem nas Estatísticas.

**Permissão.** Em **Configurações › Claude e assistentes (MCP)**: *Desligado* (padrão), *Somente
leitura* (as ferramentas de escrita nem aparecem para o assistente) ou *Leitura e escrita*. Vale na
hora, sem reiniciar o app. Nenhuma chave de API fica no app: quem pensa é o assistente.

**Como funciona.** O cliente abre `dicionario --mcp`. Esse processo não abre janela: ele liga o
stdio ao app que está na bandeja por uma conexão em `127.0.0.1` protegida por uma chave aleatória
(gravada em `mcp.json` na pasta de dados do app e trocada a cada vez que o app abre). Se o app
estiver fechado, ele é aberto na bandeja. Assim o servidor usa os dicionários, o tradutor e o
corretor já carregados, e o que o assistente grava aparece na hora na janela. Nada sai do
computador além do que o próprio assistente manda para a nuvem dele.

### Ligar no Claude Desktop

1. Instale o [Claude Desktop](https://claude.ai/download) e abra-o uma vez.
2. No Dicionário, abra **Configurações › Claude e assistentes (MCP)**, escolha *Somente leitura* ou
   *Leitura e escrita* e clique em **Salvar**. A seção mostra "Servidor ligado neste computador".
3. Clique em **Adicionar ao Claude Desktop**. O app põe o servidor `dicionario` no
   `claude_desktop_config.json` sem mexer nos outros servidores e guarda uma cópia do arquivo
   anterior em `claude_desktop_config.json.bak`. O arquivo fica em `~/.config/Claude`.
4. Feche o Claude Desktop pelo ícone da bandeja (**Sair**; fechar a janela não basta) e abra de
   novo. Em **Configurações › Desenvolvedor** (ou no menu de ferramentas da conversa) aparece
   `dicionario` com as ferramentas.
5. Peça algo, como "quais palavras eu mais busquei esta semana?". Na primeira vez, o Claude pede
   permissão para cada ferramenta.

À mão, em vez do passo 3: no Claude Desktop, **Configurações › Desenvolvedor › Editar
configuração**, e cole o trecho do botão **Copiar configuração** (ou junte-o ao `mcpServers` que já
existir):

```json
{
  "mcpServers": {
    "dicionario": {
      "command": "/caminho/para/dicionario",
      "args": ["--mcp"]
    }
  }
}
```

No Claude Code: `claude mcp add dicionario -- /caminho/para/dicionario --mcp`.

Se o app mudar de pasta, a seção avisa e o botão vira **Atualizar no Claude Desktop**. Se o MCP
estiver desligado ou o app não abrir, o servidor continua respondendo com uma única ferramenta,
`estado_do_app`, que explica ao assistente o que o usuário precisa fazer. O log do servidor fica
em **Configurações › Desenvolvedor › dicionario › Abrir log** no Claude Desktop.

Para testar sem o Claude, com o app aberto (`npm run tauri dev`) e o MCP ligado, o
[MCP Inspector](https://github.com/modelcontextprotocol/inspector) abre uma página com as
ferramentas: `npx @modelcontextprotocol/inspector target/debug/dicionario --mcp`.

## Decisões padrão

Veja [docs/decisoes.md](docs/decisoes.md): atalhos, idiomas da v0.1 e fontes de dados.

## Licença

A licença do código ainda não foi definida. Os dados dos dicionários terão as licenças das fontes
(Wiktionary CC BY-SA 4.0, Tatoeba CC BY 2.0 FR etc.) e nunca entram no Git.
