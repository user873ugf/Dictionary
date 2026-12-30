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
  e o CI roda só num contêiner do Arch. O commit `d99633d` é a última versão com Windows.
- O núcleo (dicionário, tradutor, corretor, histórico, flashcards, MCP) foi reaproveitado. Saiu só o
  que lia e marcava os outros programas no Windows: UI Automation, OCR, a janela transparente do
  sublinhado, o selo e o balão. O desenho dessas telas (`Balloon.svelte`, `overlay.rs`) e o
  deslocamento das marcas enquanto se digita (`shift_issues`) estão nesse commit, para consulta.
- Sem instalador do Tauri (`bundle.active: false`): o pacote será um PKGBUILD.

## Leitura do campo em foco

- O texto só é lido de controles editáveis. Na dúvida, não lê. Campos de senha também ficam de fora
  quando o app não responde se o campo é de senha.
- A verificação usa o modo estrito da detecção de idioma (sem palpite para frase curta sozinha).
- O histórico recebe só o erro (palavra, tipo, regra, correção).
- Verifica depois de 0,5 s parado (antes 1,5 s; o valor antigo salvo é trocado).
- O padrão das marcas é linha reta com fundo leve, para não confundir com a onda vermelha dos outros
  corretores. Cada tipo de erro tem aparência própria, salva nas configurações.
- O texto vem do AT-SPI, por eventos: nada é lido enquanto nada muda. O corretor desligado solta a
  conexão, e os programas deixam de montar a árvore de acessibilidade para ele.
- O que se aprendeu medindo:
  - **Chromium** (Brave, Discord, Obsidian): sem `--force-renderer-accessibility` não informa o
    texto. As posições só estão certas em coordenadas de "tela", e a janela informada tem 10 px
    invisíveis de cada lado. Num texto com links, ele lista como filhos pedaços que já estão no
    parágrafo; o leitor segue só os filhos indicados por `Hypertext`, na ordem de leitura.
  - **GTK 4:** só responde em coordenadas de "janela", e o retângulo de um trecho vem com a largura
    do primeiro caractere; o leitor completa com o último.

## Marcas dentro das janelas (plugin do Hyprland)

- As marcas são desenhadas por um plugin do Hyprland como parte da janela, e não por uma janela
  transparente por cima. Por isso andam com ela sem atraso, inclusive nas animações.
- O plugin só desenha, avisa os cliques e a rolagem. Ele não recebe texto: só retângulos, cores e a
  quantidade de erros. Quem lê e decide é o app.
- Um plugin só vale para a versão exata do Hyprland, então o app leva o código dele e o compila na
  máquina do usuário, uma vez por versão.
- Um plugin com defeito derruba a sessão. Antes de carregar, o app grava um aviso em disco e o apaga
  quando o plugin responde. Se o aviso ainda estiver lá na próxima vez, o plugin não é carregado
  sozinho.
- Ao rolar ou mudar o tamanho da janela, as marcas somem e voltam quando o texto para no lugar, para
  nunca apontarem a palavra errada.
- O selo fica dentro do campo, à direita. Ao lado do campo ele cobria os botões das caixas de mensagem
  (o de enviar do Claude, por exemplo). Se o texto chega até ali, ele vai para cima do campo.
- O Chromium não informa a posição das palavras na barra de endereço, só a do campo. O app mede o
  texto com a mesma fonte (a da interface do sistema, em 14 px, tamanho fixo no Chromium). Só vale
  para essa barra, reconhecida pela classe, que termina em `OmniboxViewViews` (no Brave é
  `BraveOmniboxViewViews`).

## Programas feitos em Chromium

- Brave, Discord, Obsidian, Claude e outros só informam o texto se abrem com
  `--force-renderer-accessibility`. Ligar a acessibilidade do sistema antes de abri-los não basta
  (testado no Brave e no Electron).
- O app põe a opção nos atalhos do menu, em cópias em `~/.local/share/applications`, e só depois de
  um clique do usuário. Os programas da lista de excluídos ficam de fora. Desligar desfaz tudo.

## Atalhos, popup e início automático no Hyprland

- Atalhos: `hl.bind` pelo socket do Hyprland. Nada é escrito na configuração do usuário; como a
  recarga apaga os atalhos, o app os registra de novo a cada `configreloaded`.
- Popup e balão usam `gtk-layer-shell`. É o que permite escolher a posição na tela no Wayland, e o
  balão abrir sem tirar o foco do programa. O clique fora chega por um `bind` temporário do botão
  do mouse, que não consome o clique.
- Início automático: serviço do systemd do usuário, porque o Hyprland não abre os programas da pasta
  `autostart`.
- O texto selecionado vem da seleção primária. Nenhuma tecla é simulada.

## Aba Raio-X

- Analisador: os modelos XLM-RoBERTa do COMBO-NLP. O UDPipe 1, bem menor (17 MB), errava a função em
  uma de cada cinco palavras nos mesmos textos de teste, o que não serve para ensinar.
- Sem Python nem outro programa: a rede roda em Rust puro (`crates/syntax-core`), com os pesos em
  8 bits. A tabela de palavras, dois terços do modelo, é lida do disco conforme a palavra aparece.
- O modelo original nunca é gravado: é convertido enquanto baixa. A revisão e o SHA-256 são fixos.
- O modelo usa as etiquetas das Universal Dependencies. `school.rs` as traduz para a gramática
  ensinada no Brasil, e `lexicon.rs` tem as listas de regência. Quando só o sentido decide, a palavra
  leva um aviso de dúvida em vez de uma resposta seca.
- Abaixo de 95% de confiança a palavra também leva o aviso: são 4% das palavras em português e 6% em
  inglês, e cerca de metade delas estava mesmo errada nos testes.
- Tempo, modo e pessoa dos verbos em português são conferidos com a conjugação do dicionário, porque o
  modelo às vezes escolhe uma leitura que a forma não tem ("Dei" na 3ª pessoa).
- As correções da pessoa valem só para a mesma frase; elas não ensinam o modelo.
- Ficaram para depois: pontuação, sentido, exercícios e comparação entre idiomas.
