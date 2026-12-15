# Decisões padrão

O plano deixou três decisões em aberto. A fase 0 adota os padrões abaixo,
todos concentrados em poucos lugares do código para serem fáceis de trocar.

| Decisão | Padrão adotado | Onde mudar |
| --- | --- | --- |
| Atalhos globais | `Ctrl+Alt+T` traduz a seleção, `Ctrl+Alt+D` abre no dicionário (`Cmd+Option` no macOS) | `src-tauri/src/settings.rs` (`DEFAULT_TRANSLATE_SHORTCUT`, `DEFAULT_DICTIONARY_SHORTCUT`) |
| Idiomas da v0.1 | Só português e inglês: pacotes `pt.sqlite`, `en.sqlite` e `en-pt.sqlite` | `crates/dict-core/src/language.rs` (`Language`, `Language::ALL`, `DictionaryPack::DEFAULT`) |
| Dicionários pagos | Só fontes abertas (Wiktionary, WordNet, Tatoeba, OPUS) | `src-tauri/src/settings.rs` (`DataSourcePolicy`) |

Observações:

- No Ubuntu/GNOME, `Ctrl+Alt+T` já abre o terminal. Quando os atalhos forem
  registrados (fase 1), o app vai avisar se o registro falhar, e o usuário
  poderá trocar o atalho nas configurações.
- Os atalhos ainda não são registrados na fase 0; só ficam definidos como padrão.
