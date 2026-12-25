# Decisões padrão

O plano deixou três decisões em aberto. A fase 0 adota os padrões abaixo,
todos concentrados em poucos lugares do código para serem fáceis de trocar.

| Decisão | Padrão adotado | Onde mudar |
| --- | --- | --- |
| Atalhos globais | `Ctrl+Alt+T` traduz a seleção, `Ctrl+Alt+D` abre no dicionário | `src-tauri/src/settings.rs` (`DEFAULT_TRANSLATE_SHORTCUT`, `DEFAULT_DICTIONARY_SHORTCUT`) |
| Idiomas da v0.1 | Só português e inglês: pacotes `pt.sqlite`, `en.sqlite` e `en-pt.sqlite` | `crates/dict-core/src/language.rs` (`Language`, `Language::ALL`, `DictionaryPack::DEFAULT`) |
| Dicionários pagos | Só fontes abertas (Wiktionary, WordNet, Tatoeba, OPUS) | `src-tauri/src/settings.rs` (`DataSourcePolicy`) |

Observações:

- A tela de configurações avisa sobre conflitos conhecidos (atalhos só com
  Ctrl, Ctrl+Alt que vira AltGr no teclado ABNT2). Se outro programa já usar o
  atalho, o registro falha, o app abre direto nas configurações e mostra o erro.
- Início automático: ligado por padrão, mas só é aplicado no sistema pela
  versão instalada (release) ou quando o usuário salva a tela de
  configurações. Assim o `npm run tauri dev` não registra o executável de
  teste no início do sistema.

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

## Idioma de cada frase no corretor (fase 8A)

- Lingua em vez do detector do próprio LanguageTool: o do LanguageTool decide um idioma para o texto
  inteiro e erra em frases curtas; o Lingua é o mais preciso em textos curtos, roda offline e é Rust.
  Só os modelos de português, inglês, espanhol, francês, alemão e italiano entram (~15 MB no
  executável); são carregados na primeira detecção.
- Limites em `crates/lang-detect/src/lib.rs` (`Options::default`): 3 palavras e 12 letras para uma
  frase ter o idioma por si só, 70% de confiança, 90% para uma frase curta escapar do idioma das
  vizinhas. Errar para o lado de não apontar: uma frase sem idioma claro não é verificada.
- Palavras estrangeiras são conferidas só para erros de ortografia de uma palavra, e só nos
  dicionários dos idiomas ligados. Uma palavra que é a forma sem acento de outra do próprio idioma
  ("nao") continua erro, mesmo que exista em outro.

## Só Arch Linux com Hyprland

- Desde 25/12/2026 o app é feito só para Arch Linux com Hyprland. O código de Windows e macOS saiu,
  e o CI roda só num contêiner do Arch. A tag `windows-final` guarda a última versão com Windows.
- O núcleo (dicionário, tradutor, corretor, histórico, flashcards, MCP) foi reaproveitado. Saiu só o
  que lia e marcava os outros programas no Windows: UI Automation, OCR, a janela transparente do
  sublinhado, o selo e o balão. O desenho dessas telas (`Balloon.svelte`, `overlay.rs`) e o
  deslocamento das marcas enquanto se digita (`shift_issues`) estão na tag, para consulta.
- Sem instalador do Tauri (`bundle.active: false`): o pacote será um PKGBUILD.

## Leitura do campo em foco

- O texto só é lido de controles editáveis. Na dúvida, não lê. Campos de senha também ficam de fora
  quando o app não responde se o campo é de senha.
- A verificação usa o modo estrito da detecção de idioma (sem palpite para frase curta sozinha).
- O histórico recebe só o erro (palavra, tipo, regra, correção).
- Verifica depois de 0,5 s parado (antes 1,5 s; o valor antigo salvo é trocado).
- O padrão das marcas é linha reta com fundo leve, para não confundir com a onda vermelha dos outros
  corretores. Cada tipo de erro tem aparência própria, salva nas configurações.
