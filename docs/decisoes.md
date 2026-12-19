# Decisões padrão

O plano deixou três decisões em aberto. A fase 0 adota os padrões abaixo,
todos concentrados em poucos lugares do código para serem fáceis de trocar.

| Decisão | Padrão adotado | Onde mudar |
| --- | --- | --- |
| Atalhos globais | `Ctrl+Alt+T` traduz a seleção, `Ctrl+Alt+D` abre no dicionário (`Cmd+Option` no macOS) | `src-tauri/src/settings.rs` (`DEFAULT_TRANSLATE_SHORTCUT`, `DEFAULT_DICTIONARY_SHORTCUT`) |
| Idiomas da v0.1 | Só português e inglês: pacotes `pt.sqlite`, `en.sqlite` e `en-pt.sqlite` | `crates/dict-core/src/language.rs` (`Language`, `Language::ALL`, `DictionaryPack::DEFAULT`) |
| Dicionários pagos | Só fontes abertas (Wiktionary, WordNet, Tatoeba, OPUS) | `src-tauri/src/settings.rs` (`DataSourcePolicy`) |

Observações:

- No Ubuntu/GNOME, `Ctrl+Alt+T` já abre o terminal. A tela de configurações
  avisa sobre isso e sobre outros conflitos conhecidos (atalhos só com Ctrl,
  tecla Win, Ctrl+Alt que vira AltGr no teclado ABNT2). Se outro programa já
  usar o atalho, o registro falha, o app abre direto nas configurações e
  mostra o erro.
- Início automático: ligado por padrão, mas só é aplicado no sistema pela
  versão instalada (release) ou quando o usuário salva a tela de
  configurações. Assim o `npm run tauri dev` não registra o executável de
  teste no início do Windows.

## Servidor MCP (fase 7B)

- O servidor é o próprio executável com `--mcp`, e não um segundo programa: não precisa de
  instalador à parte, e o caminho para o Claude Desktop é o do app. Esse processo é só uma ponte
  (stdio ↔ `127.0.0.1` com chave aleatória) para o app aberto, que já tem dicionários, tradutor e
  corretor carregados; abrir tudo de novo a cada conversa levaria segundos e o dobro de memória.
- Começa desligado. "Somente leitura" esconde as ferramentas de escrita do assistente, em vez de só
  recusá-las.
- As consultas feitas pelo MCP não entram no histórico, para as Estatísticas mostrarem só o que o
  usuário buscou.
- O protocolo atende as duas gerações do MCP: com `initialize` (até 2025-11-25, a que o Claude
  Desktop usa) e sem estado (2026-07-28, com `server/discover`).
