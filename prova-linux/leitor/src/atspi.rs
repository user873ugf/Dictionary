//! Conversa com o AT-SPI pelo D-Bus, só com as chamadas que a prova usa.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Type, Value};

use crate::texto::Caixa;

pub type Erro = Box<dyn std::error::Error>;

const ACESSIVEL: &str = "org.a11y.atspi.Accessible";
const TEXTO: &str = "org.a11y.atspi.Text";
const HIPERTEXTO: &str = "org.a11y.atspi.Hypertext";
const HIPERLINK: &str = "org.a11y.atspi.Hyperlink";
const COMPONENTE: &str = "org.a11y.atspi.Component";
const PROPRIEDADES: &str = "org.freedesktop.DBus.Properties";
const EVENTO_OBJETO: &str = "org.a11y.atspi.Event.Object";
const REGISTRO: &str = "org.a11y.atspi.Registry";

/// De onde o programa conta as posições. No Wayland nenhum programa sabe onde
/// está na tela, então `Tela` também conta do canto da janela dele. Os dois
/// existem aqui porque cada programa acerta só em um: o Chromium, por exemplo,
/// responde o texto em `Janela` contando do canto da página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    Tela = 0,
    Janela = 1,
}

// Números dos estados e papéis no AT-SPI (atspi-constants.h).
pub const ATIVA: u32 = 1;
pub const EDITAVEL: u32 = 7;
pub const EM_FOCO: u32 = 12;
pub const APARECENDO: u32 = 25;
pub const PAPEL_SENHA: u32 = 40;
pub const PAPEL_TERMINAL: u32 = 60;
const PAPEIS_DE_JANELA: [u32; 3] = [16, 23, 69]; // dialog, frame, window

/// Endereço de um elemento: a conexão do programa e o caminho dentro dele.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct No {
    pub dono: String,
    pub caminho: OwnedObjectPath,
}

/// Estados de um elemento, um bit por estado.
#[derive(Debug, Clone, Copy, Default)]
pub struct Estados(u64);

impl Estados {
    pub fn tem(self, estado: u32) -> bool {
        self.0 >> estado & 1 == 1
    }
}

pub struct Atspi {
    barramento: Connection,
}

impl Atspi {
    /// Liga a acessibilidade (os programas só montam a árvore quando alguém
    /// pede) e conecta no barramento dela.
    pub fn conectar() -> Result<Atspi, Erro> {
        let sessao = Connection::session()?;
        sessao.call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some(PROPRIEDADES),
            "Set",
            &("org.a11y.Status", "IsEnabled", Value::from(true)),
        )?;
        let endereco: String = sessao
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )?
            .body()
            .deserialize()?;
        let barramento = Builder::address(endereco.as_str())?
            .method_timeout(Duration::from_millis(1500))
            .build()?;
        Ok(Atspi { barramento })
    }

    /// Manda para `canal` cada elemento que recebe o foco.
    pub fn avisar_foco(&self, canal: Sender<No>) -> Result<(), Erro> {
        self.barramento.call_method(
            Some(REGISTRO),
            "/org/a11y/atspi/registry",
            Some(REGISTRO),
            "RegisterEvent",
            &("object:state-changed:focused",),
        )?;
        let regra = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(EVENTO_OBJETO)?
            .member("StateChanged")?
            .build();
        let eventos = MessageIterator::for_match_rule(regra, &self.barramento, Some(256))?;
        std::thread::spawn(move || {
            for mensagem in eventos.flatten() {
                let corpo = mensagem.body();
                let Some((detalhe, ligou)) = detalhe_do_evento(&corpo) else {
                    continue;
                };
                if detalhe != "focused" || ligou != 1 {
                    continue;
                }
                let cabecalho = mensagem.header();
                let (Some(dono), Some(caminho)) = (cabecalho.sender(), cabecalho.path()) else {
                    continue;
                };
                let no = No {
                    dono: dono.to_string(),
                    caminho: caminho.to_owned().into(),
                };
                if canal.send(no).is_err() {
                    return;
                }
            }
        });
        Ok(())
    }

    fn chamar<B, R>(&self, no: &No, interface: &str, metodo: &str, corpo: &B) -> zbus::Result<R>
    where
        B: Serialize + DynamicType,
        R: DeserializeOwned + Type,
    {
        self.barramento
            .call_method(
                Some(no.dono.as_str()),
                no.caminho.as_str(),
                Some(interface),
                metodo,
                corpo,
            )?
            .body()
            .deserialize()
    }

    fn propriedade(&self, no: &No, interface: &str, nome: &str) -> zbus::Result<OwnedValue> {
        self.chamar(no, PROPRIEDADES, "Get", &(interface, nome))
    }

    pub fn programas(&self) -> Vec<No> {
        self.filhos(&No {
            dono: REGISTRO.into(),
            caminho: raiz(),
        })
    }

    pub fn filhos(&self, no: &No) -> Vec<No> {
        self.chamar::<_, Vec<(String, OwnedObjectPath)>>(no, ACESSIVEL, "GetChildren", &())
            .unwrap_or_default()
            .into_iter()
            .map(|(dono, caminho)| No { dono, caminho })
            .collect()
    }

    /// Só os filhos que têm um marcador `OBJETO` no texto do elemento. O
    /// Chromium também lista como filhos os pedaços de texto que já estão no
    /// próprio elemento, e ler todos repetiria palavras. Vazio se o programa
    /// não oferece essa informação.
    pub fn embutidos(&self, no: &No) -> Vec<No> {
        let total: i32 = self
            .chamar(no, HIPERTEXTO, "GetNLinks", &())
            .unwrap_or_default();
        (0..total)
            .filter_map(|i| {
                let (dono, caminho): (String, OwnedObjectPath) =
                    self.chamar(no, HIPERTEXTO, "GetLink", &(i,)).ok()?;
                let (dono, caminho): (String, OwnedObjectPath) = self
                    .chamar(&No { dono, caminho }, HIPERLINK, "GetObject", &(0i32,))
                    .ok()?;
                Some(No { dono, caminho })
            })
            .collect()
    }

    pub fn estados(&self, no: &No) -> Estados {
        let partes: Vec<u32> = self
            .chamar(no, ACESSIVEL, "GetState", &())
            .unwrap_or_default();
        let parte = |i: usize| u64::from(partes.get(i).copied().unwrap_or(0));
        Estados(parte(0) | parte(1) << 32)
    }

    pub fn papel(&self, no: &No) -> Option<u32> {
        self.chamar(no, ACESSIVEL, "GetRole", &()).ok()
    }

    /// A janela que contém o elemento.
    pub fn janela_de(&self, no: &No) -> Option<No> {
        let mut atual = no.clone();
        for _ in 0..200 {
            if PAPEIS_DE_JANELA.contains(&self.papel(&atual)?) {
                return Some(atual);
            }
            let pai = self.propriedade(&atual, ACESSIVEL, "Parent").ok()?;
            let (dono, caminho) = <(String, OwnedObjectPath)>::try_from(pai).ok()?;
            atual = No { dono, caminho };
        }
        None
    }

    /// Nome e descrição do elemento (o rótulo do campo, não o texto dele).
    pub fn rotulos(&self, no: &No) -> [String; 2] {
        ["Name", "Description"].map(|p| {
            self.propriedade(no, ACESSIVEL, p)
                .ok()
                .and_then(|v| String::try_from(v).ok())
                .unwrap_or_default()
        })
    }

    pub fn nome_do_programa(&self, no: &No) -> String {
        let [nome, _] = self.rotulos(&No {
            dono: no.dono.clone(),
            caminho: raiz(),
        });
        nome
    }

    pub fn pid(&self, no: &No) -> Option<u32> {
        self.barramento
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "GetConnectionUnixProcessID",
                &(no.dono.as_str(),),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()
    }

    /// Texto do elemento, até `maximo` caracteres. `None` se ele não tem texto.
    pub fn texto(&self, no: &No, maximo: i32) -> Option<String> {
        let total: i32 = self
            .propriedade(no, TEXTO, "CharacterCount")
            .ok()?
            .try_into()
            .ok()?;
        if total <= 0 {
            return Some(String::new());
        }
        self.chamar(no, TEXTO, "GetText", &(0i32, total.min(maximo)))
            .ok()
    }

    /// Posição de um trecho do texto (início e fim em caracteres).
    pub fn caixa_do_trecho(&self, no: &No, inicio: i32, fim: i32, origem: Origem) -> Option<Caixa> {
        let caixa = |r: (i32, i32, i32, i32)| Caixa {
            x: r.0,
            y: r.1,
            largura: r.2,
            altura: r.3,
        };
        let trecho = self
            .chamar(no, TEXTO, "GetRangeExtents", &(inicio, fim, origem as u32))
            .map(caixa)
            .ok()?;
        // O GTK 4 devolve só a largura do primeiro caractere: completa com o
        // último, se ele estiver na mesma linha.
        let ultimo = self
            .chamar(no, TEXTO, "GetCharacterExtents", &(fim - 1, origem as u32))
            .map(caixa);
        Some(match ultimo {
            Ok(u) if !u.vazia() && u.mesma_linha(&trecho) => trecho.unida(&u),
            _ => trecho,
        })
    }

    pub fn caixa(&self, no: &No, origem: Origem) -> Option<Caixa> {
        let (x, y, largura, altura) = self
            .chamar::<_, ((i32, i32, i32, i32),)>(no, COMPONENTE, "GetExtents", &(origem as u32,))
            .ok()?
            .0;
        Some(Caixa {
            x,
            y,
            largura,
            altura,
        })
    }
}

/// Os dois primeiros campos do evento: o nome do estado e se ele ligou. O
/// último campo muda de tipo com o programa (GTK e Chromium mandam um
/// dicionário, o Qt manda o endereço do elemento).
fn detalhe_do_evento(corpo: &zbus::message::Body) -> Option<(String, i32)> {
    type Dicionario = HashMap<String, OwnedValue>;
    type Endereco = (String, OwnedObjectPath);
    corpo
        .deserialize::<(String, i32, i32, OwnedValue, Dicionario)>()
        .map(|e| (e.0, e.1))
        .or_else(|_| {
            corpo
                .deserialize::<(String, i32, i32, OwnedValue, Endereco)>()
                .map(|e| (e.0, e.1))
        })
        .ok()
}

fn raiz() -> OwnedObjectPath {
    OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").expect("caminho fixo válido")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evento<C: Serialize + DynamicType>(corpo: &C) -> zbus::Message {
        zbus::Message::signal("/a", EVENTO_OBJETO, "StateChanged")
            .unwrap()
            .build(corpo)
            .unwrap()
    }

    #[test]
    fn evento_de_foco_nos_dois_formatos() {
        let esperado = Some(("focused".to_string(), 1));
        let vazio: HashMap<String, Value> = HashMap::new();
        let gtk = evento(&("focused", 1i32, 0i32, Value::from(0i32), vazio));
        assert_eq!(detalhe_do_evento(&gtk.body()), esperado);
        let endereco = (":1.5", raiz());
        let qt = evento(&("focused", 1i32, 0i32, Value::from(0i32), endereco));
        assert_eq!(detalhe_do_evento(&qt.body()), esperado);
    }
}
