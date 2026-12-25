//! Prova de conceito: mostra no terminal o texto do campo em foco e a posição
//! de cada palavra na janela, lidos pela acessibilidade do Linux (AT-SPI).
//!
//! Não é registro de teclas: o texto vem do próprio programa. Nada vai para o
//! disco. Campos de senha, terminais e gerenciadores de senha não são lidos.

mod atspi;
mod hyprland;
mod texto;

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use atspi::{Atspi, Erro, No, Origem};
use texto::Caixa;

const INTERVALO: Duration = Duration::from_millis(300);
const PROCURAR: Duration = Duration::from_secs(2);
const MAX_CARACTERES: i32 = 10_000;
const MAX_PALAVRAS: usize = 400;
const MAX_ELEMENTOS: usize = 3000;

const SEM_RESPOSTA: &str = "o programa não respondeu";

const AJUDA: &str = "\
uso: leitor [--marcar] [--segundos N]

  --marcar      sublinha cada palavra lida, pelo plugin do Hyprland
  --segundos N  para sozinho depois de N segundos (sem isso, Ctrl+C para)";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Palavra {
    texto: String,
    caixa: Option<Caixa>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Leitura {
    NaoLido(&'static str),
    Campo {
        origem: Origem,
        caixa: Option<Caixa>,
        /// A janela inteira, como o programa a informa.
        quadro: Option<Caixa>,
        palavras: Vec<Palavra>,
    },
}

fn main() {
    if let Err(e) = rodar() {
        eprintln!("erro: {e}");
        std::process::exit(1);
    }
}

fn rodar() -> Result<(), Erro> {
    let mut marcar = false;
    let mut limite = None;
    let mut argumentos = std::env::args().skip(1);
    while let Some(a) = argumentos.next() {
        match a.as_str() {
            "--marcar" => marcar = true,
            "--segundos" => {
                let n = argumentos.next().ok_or("falta o número de segundos")?;
                limite = Some(Duration::from_secs(n.parse()?));
            }
            _ => {
                println!("{AJUDA}");
                return Ok(());
            }
        }
    }

    let atspi = Atspi::conectar()?;
    let (envia, recebe) = channel();
    atspi.avisar_foco(envia)?;
    println!("Clique num campo de texto e escreva. Ctrl+C para sair.\n");

    let comeco = Instant::now();
    let mut foco = None;
    let mut procurado: Option<Instant> = None;
    let mut ultima: Option<(No, Leitura)> = None;
    while limite.is_none_or(|l| comeco.elapsed() < l) {
        match recebe.recv_timeout(INTERVALO) {
            Ok(no) => foco = Some(recebe.try_iter().last().unwrap_or(no)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("o AT-SPI desconectou".into()),
        }
        // Um programa que já estava aberto leva alguns segundos para montar a
        // árvore de acessibilidade depois que ela é ligada.
        if foco.is_none() && procurado.is_none_or(|p| p.elapsed() > PROCURAR) {
            foco = procurar_foco(&atspi);
            procurado = Some(Instant::now());
        }
        let Some(no) = &foco else { continue };

        let inicio = Instant::now();
        let programa = nome_curto(&atspi, no);
        let leitura = ler(&atspi, no, &programa);
        let tempo = inicio.elapsed();
        if leitura == Leitura::NaoLido(SEM_RESPOSTA) {
            // O programa fechou ou trocou o campo: procura de novo.
            foco = None;
            if marcar {
                hyprland::limpar();
            }
            continue;
        }
        if ultima
            .as_ref()
            .is_some_and(|(n, l)| n == no && *l == leitura)
        {
            continue;
        }
        let janela = hyprland::janela_ativa(atspi.pid(no));
        let pronta = na_janela(leitura.clone(), janela.as_ref().ok());
        mostrar(&programa, &pronta, tempo);
        if marcar {
            let r = janela.and_then(|j| hyprland::marcar(&j, &caixas_boas(&pronta)));
            if let Err(e) = r {
                eprintln!("  sem marcas: {e}\n");
            }
        }
        ultima = Some((no.clone(), leitura));
    }
    if marcar {
        hyprland::limpar();
    }
    Ok(())
}

/// Nome que o programa informa e o do executável.
fn nome_curto(atspi: &Atspi, no: &No) -> [String; 2] {
    let executavel = atspi
        .pid(no)
        .and_then(|pid| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    [atspi.nome_do_programa(no), executavel]
}

/// O campo que já estava em foco quando o leitor abriu.
fn procurar_foco(atspi: &Atspi) -> Option<No> {
    let janelas = atspi
        .programas()
        .into_iter()
        .flat_map(|programa| atspi.filhos(&programa));
    for janela in janelas {
        // Nem todo programa marca a própria janela como ativa: nesse caso vale
        // o que o Hyprland diz.
        if !atspi.estados(&janela).tem(atspi::ATIVA)
            && hyprland::janela_ativa(atspi.pid(&janela)).is_err()
        {
            continue;
        }
        let mut fila = VecDeque::from([janela]);
        let mut vistos = HashSet::new();
        while let Some(no) = fila.pop_front() {
            if vistos.len() >= MAX_ELEMENTOS {
                break;
            }
            if !vistos.insert(no.clone()) {
                continue;
            }
            let estados = atspi.estados(&no);
            if estados.tem(atspi::EM_FOCO) && estados.tem(atspi::EDITAVEL) {
                return Some(no);
            }
            if estados.tem(atspi::APARECENDO) {
                fila.extend(atspi.filhos(&no));
            }
        }
    }
    None
}

/// Lê o campo. As recusas vêm todas antes de pedir o texto.
fn ler(atspi: &Atspi, no: &No, programa: &[String; 2]) -> Leitura {
    if texto::excluido(&[&programa[0], &programa[1]]) {
        return Leitura::NaoLido("programa excluído (senhas ou terminal)");
    }
    match atspi.papel(no) {
        None => return Leitura::NaoLido(SEM_RESPOSTA),
        Some(atspi::PAPEL_SENHA) => return Leitura::NaoLido("campo de senha"),
        Some(atspi::PAPEL_TERMINAL) => return Leitura::NaoLido("terminal"),
        Some(_) => {}
    }
    if !atspi.estados(no).tem(atspi::EDITAVEL) {
        return Leitura::NaoLido("o foco não está num campo de texto");
    }
    let [nome, descricao] = atspi.rotulos(no);
    if texto::sensivel(&[&nome, &descricao]) {
        return Leitura::NaoLido("campo de cartão, código ou senha");
    }

    let quadro = atspi.janela_de(no);
    let mut primeira = None;
    for origem in [Origem::Tela, Origem::Janela] {
        let mut palavras = Vec::new();
        if !juntar(atspi, no, origem, &mut palavras, &mut 0) {
            return Leitura::NaoLido("o programa não informa o texto deste campo");
        }
        let campo = Leitura::Campo {
            origem,
            caixa: atspi.caixa(no, origem),
            quadro: quadro.as_ref().and_then(|q| atspi.caixa(q, origem)),
            palavras,
        };
        // Fica a primeira origem em que alguma palavra cai dentro do campo.
        if !caixas_boas(&campo).is_empty() {
            return campo;
        }
        primeira.get_or_insert(campo);
    }
    primeira.expect("o laço sempre guarda uma leitura")
}

/// Posições das palavras que caem dentro do campo (as outras estão roladas
/// para fora da vista ou o programa respondeu errado).
fn caixas_boas(leitura: &Leitura) -> Vec<Caixa> {
    match leitura {
        Leitura::Campo {
            caixa: Some(campo),
            palavras,
            ..
        } => palavras
            .iter()
            .filter_map(|p| p.caixa)
            .filter(|c| c.dentro_de(campo))
            .collect(),
        _ => Vec::new(),
    }
}

/// Passa as posições para o canto da janela que o Hyprland desenha.
fn na_janela(leitura: Leitura, janela: Option<&hyprland::Janela>) -> Leitura {
    let Leitura::Campo {
        origem,
        caixa,
        quadro: Some(quadro),
        palavras,
    } = leitura
    else {
        return leitura;
    };
    let (largura, altura) = janela.map_or((0, 0), |j| (j.largura, j.altura));
    let ajuste = texto::ajuste(&quadro, largura, altura);
    Leitura::Campo {
        origem,
        caixa: caixa.map(|c| c.deslocada(ajuste)),
        quadro: Some(quadro),
        palavras: palavras
            .into_iter()
            .map(|p| Palavra {
                caixa: p.caixa.map(|c| c.deslocada(ajuste)),
                ..p
            })
            .collect(),
    }
}

/// Junta as palavras do elemento e dos filhos (editores como o Obsidian põem
/// cada parágrafo num elemento). Devolve `false` se não havia texto nenhum.
fn juntar(
    atspi: &Atspi,
    no: &No,
    origem: Origem,
    saida: &mut Vec<Palavra>,
    elementos: &mut usize,
) -> bool {
    *elementos += 1;
    if *elementos > MAX_ELEMENTOS || saida.len() >= MAX_PALAVRAS {
        return true;
    }
    let texto = atspi.texto(no, MAX_CARACTERES);
    if let Some(texto) = &texto {
        for (inicio, fim, palavra) in texto::palavras(texto) {
            if saida.len() >= MAX_PALAVRAS {
                return true;
            }
            saida.push(Palavra {
                caixa: atspi
                    .caixa_do_trecho(no, inicio, fim, origem)
                    .filter(|c| !c.vazia()),
                texto: palavra,
            });
        }
    }
    let tem_filhos = match &texto {
        Some(t) => t.contains(texto::OBJETO),
        None => true,
    };
    let mut achou = texto.is_some();
    if tem_filhos {
        let mut filhos = atspi.embutidos(no);
        if filhos.is_empty() {
            filhos = atspi.filhos(no);
        }
        for filho in filhos {
            if atspi.papel(&filho) != Some(atspi::PAPEL_SENHA) {
                achou |= juntar(atspi, &filho, origem, saida, elementos);
            }
        }
    }
    achou
}

fn mostrar(programa: &[String; 2], leitura: &Leitura, tempo: Duration) {
    let [nome, executavel] = programa;
    let ms = tempo.as_millis();
    match leitura {
        Leitura::NaoLido(motivo) => println!("[{nome} / {executavel}] não lido: {motivo}\n"),
        Leitura::Campo {
            origem,
            caixa,
            quadro,
            palavras,
        } => {
            println!(
                "[{nome} / {executavel}] {} palavras, {} com posição dentro do campo, {ms} ms",
                palavras.len(),
                caixas_boas(leitura).len()
            );
            if let Some(c) = caixa {
                println!("  campo: x={} y={} {}x{}", c.x, c.y, c.largura, c.altura);
            }
            if let Some(q) = quadro {
                println!(
                    "  janela informada: {}x{} ({origem:?})",
                    q.largura, q.altura
                );
            }
            for p in palavras.iter().take(15) {
                match p.caixa {
                    Some(c) => println!(
                        "  {:<20} x={} y={} {}x{}",
                        p.texto, c.x, c.y, c.largura, c.altura
                    ),
                    None => println!("  {:<20} sem posição", p.texto),
                }
            }
            if palavras.len() > 15 {
                println!("  ... mais {}", palavras.len() - 15);
            }
            println!();
        }
    }
}
