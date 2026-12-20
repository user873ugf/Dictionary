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

## Leitura do campo em foco (fase 8B)

- Leitura por consulta (a cada 0,25 s, `GetFocusedElement`) em vez de eventos da UI Automation: é
  simples, não precisa de uma thread com fila de mensagens e só pergunta o campo em foco. Não há
  gancho de teclado.
- O texto só é lido de controles editáveis: `Edit`, ou um controle com TextPattern cujo texto diz
  explicitamente "não é somente leitura" (Word, campos `contenteditable` do navegador). Na dúvida,
  não lê. Campos de senha também ficam de fora quando o app não responde se o campo é de senha.
- A verificação usa o modo estrito da detecção de idioma (sem palpite para frase curta sozinha).
- Nesta fase nada vai para o histórico. A 8C grava só o erro (palavra, tipo, regra, correção).

## Sublinhado e balão (fase 8C)

- O "clique na palavra" é detectado pelo cursor de texto: quando ele muda de lugar e para dentro de
  um erro, sem o texto mudar, o balão abre. Assim não há gancho de mouse nem de teclado, e a camada
  do sublinhado pode deixar passar todos os cliques para o app.
- A camada e o balão são janelas que não recebem foco (`focusable(false)`): o campo em que o usuário
  digita continua com o foco, e o corretor continua lendo o mesmo campo. No Windows elas abrem com
  `WS_EX_NOACTIVATE` e `SW_SHOWNOACTIVATE`: um `show()` comum ativava a camada, o campo perdia o foco,
  a leitura seguinte não achava campo e o sublinhado sumia logo depois de aparecer.
- Mostrar a janela direto pelo Windows não liga o conteúdo do WebView2: ele nasce desligado (janela
  criada invisível) e o `hide()` do Tauri o desliga de novo. Sem `SetIsVisible(true)` no controlador,
  a camada aparecia vazia, e o sublinhado não aparecia mesmo com as posições certas.
- Campos Edit clássicos (o Bloco de Notas do Windows 10, muitos formulários) às vezes não dão as
  posições pelo TextPattern. Nesse caso o app pergunta direto ao campo: `EM_POSFROMCHAR` para cada
  caractere do erro, `EM_GETSEL` para o cursor e a altura do cursor (`GetGUIThreadInfo`) para a
  linha. Só na classe "Edit": no RichEdit a mesma mensagem usa um ponteiro, que não atravessa
  processos.
- Nenhum corretor sublinha em todo app do Windows: o Grammarly mostra sempre um selo com o número de
  sugestões ao lado do campo, e o LanguageTool só funciona numa lista de apps aprovados. Seguimos o
  Grammarly: o selo aparece em todo campo lido, e o sublinhado é um extra onde o app dá as posições.
- Uma leitura perdida (app lento, foco sumindo por um instante) não apaga as marcas: elas só saem
  depois de 4 leituras seguidas sem o campo ou sem as posições (cerca de 1 s). Sem isso, o
  sublinhado aparecia e sumia.
- Tempo real: verifica depois de 0,5 s parado (antes 1,5 s; o valor antigo salvo é trocado). Entre
  uma verificação e outra, as marcas andam com o texto: o trecho editado é achado pelo começo e pelo
  fim iguais (alargado até a palavra inteira), e os erros que tocam nele saem. Assim nada pisca
  enquanto o usuário escreve.
- Foco fora do campo: o leitor guarda a referência ao último campo lido (nunca o texto) e continua
  medindo as posições por ela. As marcas ficam enquanto o campo está na tela com o mesmo texto;
  trechos cobertos por outra janela (`WindowFromPoint`) saem.
- OCR só como reserva das posições, nunca como fonte do texto: o texto continua vindo da UI
  Automation, e a imagem é só do retângulo do campo, ampliada 2x (o OCR do Windows lê mal letras
  pequenas), lida com `Windows.Media.Ocr` (offline) e descartada. As palavras lidas valem 0,8 s
  enquanto o texto e o retângulo não mudam. Cada palavra errada é achada pelo texto e pelas vizinhas
  (a mesma palavra pode aparecer várias vezes), com tolerância a uma letra trocada pelo OCR. As
  janelas do app usam `WDA_EXCLUDEFROMCAPTURE`, para o sublinhado não aparecer na foto.
- Ler o texto pela imagem nos apps que não dão o texto ficou de fora: o elemento em foco nesses
  apps costuma ser a janela inteira (histórico de conversa, páginas), e a foto pegaria muito mais do
  que o campo em que o usuário escreve.
- A janela em primeiro plano decide se o foco está no próprio Dicionário (pelo processo): o WebView2
  roda em outro processo (`msedgewebview2.exe`), e o elemento em foco sozinho não dizia isso. Com o
  foco no Dicionário (no balão, por exemplo) o sublinhado sai, mas os erros ficam guardados e voltam
  sem nova verificação quando o usuário volta ao mesmo campo.
- O padrão é linha reta com fundo leve, para não confundir com a onda vermelha dos corretores do
  Windows, do navegador e do Office. Cada tipo de erro tem aparência própria (cor, traço, espessura,
  opacidades, fundo, visível ou não), salva nas configurações e mandada à camada junto com as marcas.
- O sublinhado só aparece enquanto o texto está igual ao verificado; ao voltar a digitar, ele some até
  a próxima verificação (redesenhar com o texto mudando exigiria verificar de novo de qualquer jeito).
- No máximo 40 erros sublinhados por campo; as posições são lidas de novo a cada 0,25 s para
  acompanhar a rolagem e a janela sendo movida.
