# Dicionário

Dicionário (PT→PT, EN→EN, EN→PT) e tradutor 100% offline, que fica na bandeja
do sistema e é chamado por atalho sobre o texto selecionado. Feito com Rust,
Tauri 2 e Svelte 5 + TypeScript.

> Estado atual: **fase 4 (dicionário inglês→português)**. O app fica na
> bandeja, pode iniciar com o sistema e tem dois atalhos globais
> configuráveis. Ao apertar um deles, lê o texto selecionado em qualquer
> programa e, se for uma palavra ou expressão curta, mostra o verbete num
> popup perto do cursor ("went" abre "go", "fizeram" abre "fazer"). No
> atalho de tradução, uma palavra inglesa abre o verbete bilíngue no estilo
> do DeepL ("anything" → pronome: nada, qualquer coisa, algo, com frases de
> exemplo). O `builder` gera `en.sqlite` e `pt.sqlite` a partir do
> Wiktionary e `en-pt.sqlite` a partir deles e dos corpora do Tatoeba e do
> OPUS; a tradução de frases chega na fase 5.

## Uso

- `Ctrl+Alt+T`: traduzir o texto selecionado. `Ctrl+Alt+D`: abrir no dicionário.
  Os dois podem ser trocados em **Configurações**, que avisa sobre conflitos.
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
  translate-core/       # interface do tradutor, (fase 5) ct2rs + OPUS-MT
  selection/            # captura do texto selecionado por sistema
builder/                # CLI que gera os pacotes .sqlite (fase 2)
data/                   # dumps e pacotes gerados (fora do Git)
docs/                   # decisões e arquitetura
.github/workflows/      # CI
```

## Preparação (Windows, uma vez)

1. Instalar o Rust com o [rustup](https://rustup.rs/) (versão 1.92 ou mais nova).
2. Instalar o Node.js LTS.
3. Instalar o Visual Studio Build Tools com a carga "Desenvolvimento para desktop com C++".
   O WebView2 já vem no Windows 11.

No macOS: Xcode Command Line Tools. No Linux, as dependências do Tauri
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

## Decisões padrão

Veja [docs/decisoes.md](docs/decisoes.md): atalhos, idiomas da v0.1 e fontes de dados.

## Licença

A licença do código ainda não foi definida. Os dados dos dicionários terão as licenças das fontes
(Wiktionary CC BY-SA 4.0, Tatoeba CC BY 2.0 FR etc.) e nunca entram no Git.
