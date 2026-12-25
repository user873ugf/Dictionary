# Dicionário

Dicionário (PT→PT, EN→EN, EN→PT) e tradutor 100% offline, que fica na bandeja
do sistema e é chamado por atalho sobre o texto selecionado. Feito com Rust,
Tauri 2 e Svelte 5 + TypeScript.

> Estado atual: **fase 6 (interface completa)**. O app fica na
> bandeja, pode iniciar com o sistema e tem dois atalhos globais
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
  Os dois podem ser trocados em **Configurações**, que avisa sobre conflitos.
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
- No verbete de um verbo, **Conjugação** abre as tabelas de todos os tempos (português: indicativo,
  subjuntivo, imperativo e infinitivo pessoal; inglês: tempos simples e compostos com os
  auxiliares). No inglês, os sinônimos vêm também do Open English WordNet, agrupados por sentido.
- A pronúncia gravada vem do Wikimedia Commons: na primeira vez o áudio é baixado (precisa de
  internet) e fica no cache do app (`%LOCALAPPDATA%\io.github.user873ugf.dicionario\audio` no
  Windows); depois toca offline. Sem gravação, o app usa a voz do sistema.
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
- No Windows a seleção é lida por UI Automation; se o programa não expuser a
  seleção, o app simula `Ctrl+C` e depois devolve a área de transferência
  como estava. No Linux, lê a seleção primária. No macOS a captura chega na fase 7.
- As configurações ficam em `settings.json` na pasta de configuração do app
  (`%APPDATA%\io.github.user873ugf.dicionario` no Windows).

## Estrutura

```
Cargo.toml              # workspace Rust
package.json            # interface (Svelte + Vite)
src/                    # interface
src-tauri/              # app Tauri: bandeja, atalhos, popup, configurações
crates/
  dict-core/            # idiomas, normalização de consultas e busca nos pacotes
  translate-core/       # tradutor: ct2rs (CTranslate2) + OPUS-MT, detecção de idioma, frases
  selection/            # captura do texto selecionado por sistema
  doc-text/             # texto de arquivos .txt, .docx e .pdf para a aba Traduzir
  history-core/         # histórico unificado (SQLite) e estatísticas
  flashcards-core/      # flashcards do histórico e CSV para o Anki
  mcp-core/             # servidor MCP: protocolo, ferramentas e ponte stdio → app
  grammar-core/         # corretor: LanguageTool local, verificação frase por frase
  lang-detect/          # idioma de cada frase (Lingua, offline) para o corretor
  focus-text/           # campo de texto em foco (UI Automation) para o corretor global
builder/                # CLI que gera os pacotes .sqlite (fase 2)
data/                   # dumps e pacotes gerados (fora do Git)
prova-linux/            # prova de conceito no Hyprland: leitor AT-SPI e plugin (veja o README dela)
docs/                   # decisões e arquitetura
.github/workflows/      # CI
```

## Preparação (Windows, uma vez)

1. Instalar o Rust com o [rustup](https://rustup.rs/) (versão 1.92 ou mais nova).
2. Instalar o Node.js LTS.
3. Instalar o Visual Studio Build Tools com a carga "Desenvolvimento para desktop com C++".
   O WebView2 já vem no Windows 11.
4. Instalar o [CMake](https://cmake.org/download/) (ou `winget install Kitware.CMake`) e abrir
   um `cmd` novo. Ele compila o CTranslate2 do tradutor; a primeira compilação leva alguns
   minutos a mais.
5. Para converter os modelos de tradução, uma vez: o [Python](https://www.python.org/downloads/)
   3.10 ou mais novo, marcando "Add python.exe to PATH" no instalador.

No macOS: Xcode Command Line Tools e CMake. No Linux, CMake, um compilador C++ e as dependências do Tauri
(`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`);
veja os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/).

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
definida), na pasta de dados do app (`%APPDATA%\io.github.user873ugf.dicionario`
no Windows) e, no `npm run tauri dev`, na pasta `data/` do repositório.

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
na CPU, com o [Ruy](https://github.com/google/ruy) para as contas int8 (e o Accelerate no Mac),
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
No Windows, o Java roda sem janela e fecha junto com o app, mesmo se o app travar.

### Corretor no PC inteiro (Windows)

Em **Configurações › Corretor no PC inteiro**, a opção "Acompanhar o que eu escrevo em qualquer app"
(desligada por padrão) faz o app ler o campo em que você está digitando, em qualquer programa, e
verificar o texto a cada pausa curta (0,5 s), enquanto você escreve. Cada frase é corrigida no seu idioma, no
modo estrito: frase curta sem contexto não é marcada.

- **Sublinhado:** os erros ganham uma linha reta com fundo leve na cor do tipo (vermelho para
  ortografia, laranja para gramática…) por cima do próprio app, numa camada transparente que não
  recebe cliques, não tira o foco e não muda nada do que você escreveu. Enquanto você digita, as
  marcas acompanham o texto; só a palavra que você está editando perde a marca até a próxima
  verificação. A palavra que você ainda está escrevendo (no fim do texto) só é marcada quando você
  sai dela. As marcas continuam quando você clica fora do campo, enquanto ele estiver visível com o
  mesmo texto; saem se a janela for minimizada ou coberta.
- **Aparência:** em Configurações › Corretor no PC inteiro › Aparência das marcas, cada tipo de erro
  tem cor, linha (reta, ondulada, pontilhada, tracejada, dupla ou nenhuma), espessura, opacidade da
  linha, fundo e opacidade do fundo, com prévia. Desmarque um tipo para não mostrá-lo na tela. A
  caixa de texto da aba Corrigir usa a mesma aparência para marcar os erros dentro dela.
- **Selo:** um selo pequeno no canto do campo mostra quantos erros há ("3 erros"), na cor do tipo
  do primeiro erro. Ele aparece mesmo nos apps que não informam a posição das palavras (onde não há
  sublinhado). Clique nele para abrir o balão com a lista dos erros; as setas passam de um para o
  outro.
- **Balão:** clique numa palavra sublinhada (o cursor de texto parado dentro dela) e abre um balão
  com o tipo de erro, a explicação, a regra e as correções. Clicar numa correção a copia; o texto no
  app continua como está. Também tem "Ver no dicionário", "Adicionar ao dicionário pessoal" (erros
  de ortografia) e "Desligar esta regra". O balão não tira o foco do campo.
- **Histórico:** cada erro entra uma vez no histórico (origem "PC inteiro") com a palavra, o tipo,
  a regra e a correção, sem a frase e sem o app. A palavra que você ainda está digitando (no fim do
  texto) não é gravada. Desligar "Guardar as consultas no histórico" também desliga isto.
- No fim da aba Corrigir, **Corretor no PC inteiro: o que está acontecendo** mostra o app lido, por
  que um campo não é lido, quantos erros foram achados e quantos estão sublinhados na tela, e cada
  verificação, para conferir em quais apps funciona.

Segurança:

- Não é um registro de teclas. A cada 0,25 s o app pergunta ao Windows, pela UI Automation (a mesma
  acessibilidade dos leitores de tela), qual campo está em foco e o que está escrito nele.
- O texto fica só na memória durante a verificação e é descartado. Nada dele vai para o disco ou
  para fora do computador; o histórico recebe só o erro. A aba Corrigir recebe só as palavras
  marcadas, sem o texto e sem as frases, e a lista some ao fechar o app.
- Nunca são lidos: campos de senha, campos cujo nome indica cartão, CVV, código de verificação, PIN,
  token ou CPF, os apps da lista de excluídos (já vêm 1Password, Bitwarden, Dashlane, KeePass,
  KeePassXC, LastPass e Proton Pass) e as janelas do próprio Dicionário. Essas checagens vêm antes de
  qualquer leitura.
- Só campos editáveis: a página de um site ou um documento aberto para leitura não são lidos.
- **Pausar corretor global**, no menu da bandeja (ou o botão na aba Corrigir), para tudo na hora e
  tira o sublinhado.

- **Leitura da imagem do campo (OCR):** quando o app dá o texto mas não diz onde cada palavra está,
  o app tira uma foto só do campo em que você escreve, lê as palavras com o OCR do Windows (offline),
  acha nelas as palavras erradas e descarta a imagem na hora. As janelas do Dicionário ficam fora da
  foto. Dá para desligar em Configurações.

Limites: apps que não expõem o texto ao Windows (alguns em Electron, jogos, terminais) aparecem no
aba Corrigir como "este app não expõe o texto". Campos que dão o texto mas não as posições (só
ValuePattern) são verificados e sublinhados pela leitura da imagem (OCR), que pode errar a posição
de palavras repetidas ou com letras muito pequenas. Campos com mais de 10 mil
caracteres (um documento inteiro do Word) ficam de fora por enquanto. No Linux e no macOS a opção
não faz nada.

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

**Como funciona.** O cliente abre `dicionario.exe --mcp`. Esse processo não abre janela: ele liga o
stdio ao app que está na bandeja por uma conexão em `127.0.0.1` protegida por uma chave aleatória
(gravada em `mcp.json` na pasta de dados do app e trocada a cada vez que o app abre). Se o app
estiver fechado, ele é aberto na bandeja. Assim o servidor usa os dicionários, o tradutor e o
corretor já carregados, e o que o assistente grava aparece na hora na janela. Nada sai do
computador além do que o próprio assistente manda para a nuvem dele.

### Ligar no Claude Desktop (Windows)

1. Instale o [Claude Desktop](https://claude.ai/download) e abra-o uma vez.
2. No Dicionário, abra **Configurações › Claude e assistentes (MCP)**, escolha *Somente leitura* ou
   *Leitura e escrita* e clique em **Salvar**. A seção mostra "Servidor ligado neste computador".
3. Clique em **Adicionar ao Claude Desktop**. O app põe o servidor `dicionario` no
   `claude_desktop_config.json` sem mexer nos outros servidores e guarda uma cópia do arquivo
   anterior em `claude_desktop_config.json.bak`. Ele procura o arquivo nos dois lugares que o
   Claude usa no Windows: `%APPDATA%\Claude` (instalador `.exe`) e
   `%LOCALAPPDATA%\Packages\Claude_…\LocalCache\Roaming\Claude` (Microsoft Store/MSIX).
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
      "command": "C:\\caminho\\para\\dicionario.exe",
      "args": ["--mcp"]
    }
  }
}
```

No Claude Code: `claude mcp add dicionario -- "C:\caminho\para\dicionario.exe" --mcp`.

Se o app mudar de pasta, a seção avisa e o botão vira **Atualizar no Claude Desktop**. Se o MCP
estiver desligado ou o app não abrir, o servidor continua respondendo com uma única ferramenta,
`estado_do_app`, que explica ao assistente o que o usuário precisa fazer. O log do servidor fica
em **Configurações › Desenvolvedor › dicionario › Abrir log** no Claude Desktop.

Para testar sem o Claude, com o app aberto (`npm run tauri dev`) e o MCP ligado, o
[MCP Inspector](https://github.com/modelcontextprotocol/inspector) abre uma página com as
ferramentas: `npx @modelcontextprotocol/inspector target\debug\dicionario.exe --mcp`.

## Decisões padrão

Veja [docs/decisoes.md](docs/decisoes.md): atalhos, idiomas da v0.1 e fontes de dados.

## Licença

A licença do código ainda não foi definida. Os dados dos dicionários terão as licenças das fontes
(Wiktionary CC BY-SA 4.0, Tatoeba CC BY 2.0 FR etc.) e nunca entram no Git.
