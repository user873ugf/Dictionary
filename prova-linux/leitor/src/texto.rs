//! Regras puras: o que pode ser lido e como o texto vira palavras com posição.

/// Marca que o AT-SPI põe no texto no lugar de um elemento filho (um parágrafo
/// do Obsidian, por exemplo). O texto de verdade está no filho.
pub const OBJETO: char = '\u{fffc}';

/// Retângulo em pixels, contado do canto da janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caixa {
    pub x: i32,
    pub y: i32,
    pub largura: i32,
    pub altura: i32,
}

impl Caixa {
    pub fn vazia(&self) -> bool {
        self.largura <= 0 || self.altura <= 0
    }

    pub fn mesma_linha(&self, outra: &Caixa) -> bool {
        (self.y - outra.y).abs() < self.altura.max(outra.altura) / 2
    }

    /// O menor retângulo que cobre os dois.
    pub fn unida(&self, outra: &Caixa) -> Caixa {
        let (x, y) = (self.x.min(outra.x), self.y.min(outra.y));
        Caixa {
            x,
            y,
            largura: (self.x + self.largura).max(outra.x + outra.largura) - x,
            altura: (self.y + self.altura).max(outra.y + outra.altura) - y,
        }
    }

    pub fn deslocada(self, (x, y): (i32, i32)) -> Caixa {
        Caixa {
            x: self.x + x,
            y: self.y + y,
            ..self
        }
    }

    /// Está dentro de `outra`, com folga de alguns pixels (os programas
    /// arredondam de jeitos diferentes).
    pub fn dentro_de(&self, outra: &Caixa) -> bool {
        const FOLGA: i32 = 4;
        self.x >= outra.x - FOLGA
            && self.y >= outra.y - FOLGA
            && self.x + self.largura <= outra.x + outra.largura + FOLGA
            && self.y + self.altura <= outra.y + outra.altura + FOLGA
    }
}

/// Quanto somar às posições do programa para contarem do canto da janela que o
/// Hyprland desenha. `quadro` é a janela como o programa a informa: ela pode
/// incluir uma borda invisível em volta (10 px de cada lado no Chromium), que o
/// Hyprland não conta. Supõe a borda igual dos dois lados.
pub fn ajuste(quadro: &Caixa, largura: i32, altura: i32) -> (i32, i32) {
    let borda = |dele: i32, nosso: i32| {
        if nosso > 0 {
            (dele - nosso).max(0) / 2
        } else {
            0
        }
    };
    (
        -quadro.x - borda(quadro.largura, largura),
        -quadro.y - borda(quadro.altura, altura),
    )
}

/// Palavras do texto: início e fim em caracteres (a unidade do AT-SPI).
pub fn palavras(texto: &str) -> Vec<(i32, i32, String)> {
    let mut saida = Vec::new();
    let mut atual: Option<(i32, String)> = None;
    for (posicao, c) in (0..).zip(texto.chars()) {
        // Apóstrofo e hífen só contam no meio da palavra ("don't", "guarda-chuva").
        let junta = matches!(c, '\'' | '’' | '-') && atual.is_some();
        if c.is_alphanumeric() || junta {
            atual
                .get_or_insert_with(|| (posicao, String::new()))
                .1
                .push(c);
        } else if let Some((inicio, palavra)) = atual.take() {
            fechar(&mut saida, inicio, palavra);
        }
    }
    if let Some((inicio, palavra)) = atual {
        fechar(&mut saida, inicio, palavra);
    }
    saida
}

fn fechar(saida: &mut Vec<(i32, i32, String)>, inicio: i32, palavra: String) {
    let palavra = palavra.trim_end_matches(['\'', '’', '-']).to_string();
    let fim = inicio + palavra.chars().count() as i32;
    saida.push((inicio, fim, palavra));
}

/// Programas que nunca são lidos: senhas e terminais. Comparados pelo nome do
/// executável e pelo nome que o programa informa.
const EXCLUIDOS: &[&str] = &[
    "bitwarden",
    "1password",
    "keepass",
    "protonpass",
    "proton-pass",
    "lastpass",
    "dashlane",
    "enpass",
    "seahorse",
    "secrets",
    "kwalletmanager",
    "kitty",
    "alacritty",
    "foot",
    "ghostty",
    "wezterm",
    "tabby",
    "konsole",
    "gnome-terminal",
    "ptyxis",
    "kgx",
    "xterm",
    "terminal",
    "polkit",
    "pinentry",
];

pub fn excluido(nomes: &[&str]) -> bool {
    nomes.iter().any(|nome| {
        let nome = nome.to_lowercase();
        EXCLUIDOS.iter().any(|e| {
            nome.split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|parte| parte == *e || (e.len() > 5 && parte.starts_with(e)))
        })
    })
}

/// O nome ou a descrição do campo indica senha, cartão ou código.
pub fn sensivel(rotulos: &[&str]) -> bool {
    const TRECHOS: &[&str] = &[
        "senha",
        "password",
        "passwd",
        "passcode",
        "cartão",
        "cartao",
        "card number",
        "cc-number",
        "credit card",
        "cvv",
        "cvc",
        "código de seg",
        "codigo de seg",
        "security code",
        "verificação",
        "verificacao",
        "verification code",
        "one-time",
        "one time code",
    ];
    const INTEIRAS: &[&str] = &["pin", "otp", "2fa", "token", "cpf", "iban", "ssn"];
    rotulos.iter().any(|rotulo| {
        let rotulo = rotulo.to_lowercase();
        TRECHOS.iter().any(|t| rotulo.contains(t))
            || rotulo
                .split(|c: char| !c.is_alphanumeric())
                .any(|p| INTEIRAS.contains(&p))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palavras_em_caracteres_e_nao_em_bytes() {
        let p = palavras("Não é \u{fffc} don't, guarda-chuva- 😀 fim");
        let so: Vec<&str> = p.iter().map(|(_, _, t)| t.as_str()).collect();
        assert_eq!(so, ["Não", "é", "don't", "guarda-chuva", "fim"]);
        assert_eq!((p[0].0, p[0].1), (0, 3));
        assert_eq!((p[1].0, p[1].1), (4, 5));
        assert_eq!((p[2].0, p[2].1), (8, 13));
        assert_eq!((p[4].0, p[4].1), (31, 34));
    }

    #[test]
    fn senhas_e_terminais_ficam_de_fora() {
        for nome in [
            "Bitwarden",
            "keepassxc",
            "org.wezfurlong.wezterm",
            "kitty",
            "foot",
        ] {
            assert!(excluido(&[nome]), "{nome}");
        }
        for nome in [
            "brave",
            "Discord",
            "obsidian",
            "gnome-text-editor",
            "footnote",
            "claude",
        ] {
            assert!(!excluido(&[nome]), "{nome}");
        }
    }

    #[test]
    fn campos_sensiveis_pelo_nome() {
        for nome in [
            "Senha",
            "Número do cartão",
            "PIN",
            "Enter verification code",
        ] {
            assert!(sensivel(&[nome]), "{nome}");
        }
        for nome in ["Mensagem", "Opinião", "spinner", ""] {
            assert!(!sensivel(&[nome]), "{nome}");
        }
    }

    #[test]
    fn borda_invisivel_sai_da_conta() {
        // Medido no Chromium 159: janela de 1020x636 informada com 1040x656.
        let quadro = Caixa {
            x: 0,
            y: 0,
            largura: 1040,
            altura: 656,
        };
        assert_eq!(ajuste(&quadro, 1020, 636), (-10, -10));
        // Sem borda, e sem saber o tamanho no Hyprland.
        assert_eq!(ajuste(&quadro, 1040, 656), (0, 0));
        assert_eq!(ajuste(&quadro, 0, 0), (0, 0));
        let deslocado = Caixa {
            x: 5,
            y: 7,
            ..quadro
        };
        assert_eq!(ajuste(&deslocado, 1040, 656), (-5, -7));
    }

    #[test]
    fn trecho_completado_com_o_ultimo_caractere() {
        // "fasso" no GNOME Text Editor 51: o trecho vem com 9 px.
        let trecho = Caixa {
            x: 38,
            y: 66,
            largura: 9,
            altura: 17,
        };
        let ultimo = Caixa {
            x: 73,
            y: 66,
            largura: 9,
            altura: 17,
        };
        assert!(ultimo.mesma_linha(&trecho));
        assert_eq!(
            trecho.unida(&ultimo),
            Caixa {
                largura: 44,
                ..trecho
            }
        );
        assert!(!Caixa { y: 86, ..ultimo }.mesma_linha(&trecho));
    }

    #[test]
    fn caixa_dentro_do_campo() {
        let campo = Caixa {
            x: 10,
            y: 10,
            largura: 100,
            altura: 20,
        };
        assert!(
            Caixa {
                x: 8,
                y: 12,
                largura: 30,
                altura: 15
            }
            .dentro_de(&campo)
        );
        assert!(
            !Caixa {
                x: 90,
                y: 12,
                largura: 60,
                altura: 15
            }
            .dentro_de(&campo)
        );
    }
}
