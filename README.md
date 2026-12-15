# Dicionário

Dicionário (PT→PT, EN→EN, EN→PT) e tradutor 100% offline, que fica na bandeja
do sistema e é chamado por atalho sobre o texto selecionado. Feito com Rust,
Tauri 2 e Svelte 5 + TypeScript.

> Estado atual: **fase 0 (fundação)**. O app abre uma janela com as
> informações do ambiente e os padrões; bandeja, atalhos e popup chegam na fase 1.

## Estrutura

```
Cargo.toml              # workspace Rust
package.json            # interface (Svelte + Vite)
src/                    # interface
src-tauri/              # app Tauri: janelas, comandos, (fase 1) bandeja e atalhos
crates/
  dict-core/            # idiomas, normalização de consultas, (fase 3) busca
  translate-core/       # interface do tradutor, (fase 5) ct2rs + OPUS-MT
  selection/            # captura do texto selecionado por sistema (fase 1)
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

## Decisões padrão

Veja [docs/decisoes.md](docs/decisoes.md): atalhos, idiomas da v0.1 e fontes de dados.

## Licença

A licença do código ainda não foi definida. Os dados dos dicionários terão as licenças das fontes
(Wiktionary CC BY-SA 4.0, Tatoeba CC BY 2.0 FR etc.) e nunca entram no Git.
