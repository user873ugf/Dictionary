//! Envio das posições ao plugin do Hyprland, pelo `hyprctl`.

use std::process::Command;

use crate::texto::Caixa;

fn hyprctl(argumentos: &[String]) -> Result<String, String> {
    let saida = Command::new("hyprctl")
        .args(argumentos)
        .output()
        .map_err(|e| format!("não consegui rodar o hyprctl: {e}"))?;
    Ok(String::from_utf8_lossy(&saida.stdout).trim().to_string())
}

/// Janela ativa, segundo o Hyprland.
pub struct Janela {
    pub endereco: String,
    pub largura: i32,
    pub altura: i32,
}

/// A janela ativa, se ela for do programa `pid`.
pub fn janela_ativa(pid: Option<u32>) -> Result<Janela, String> {
    let resposta = hyprctl(&["activewindow".into(), "-j".into()])?;
    let janela: serde_json::Value =
        serde_json::from_str(&resposta).map_err(|_| "o Hyprland não informou a janela ativa")?;
    let endereco = janela["address"].as_str().ok_or("nenhuma janela ativa")?;
    if janela["pid"].as_u64() != pid.map(u64::from) {
        return Err("a janela ativa é de outro programa".into());
    }
    let medida = |i: usize| janela["size"][i].as_i64().unwrap_or(0) as i32;
    Ok(Janela {
        endereco: endereco.to_string(),
        largura: medida(0),
        altura: medida(1),
    })
}

/// Sublinha `caixas` na janela.
pub fn marcar(janela: &Janela, caixas: &[Caixa]) -> Result<(), String> {
    let mut argumentos = vec![
        "dicionario".into(),
        "marcar".into(),
        janela.endereco.clone(),
    ];
    argumentos.extend(
        caixas
            .iter()
            .map(|c| format!("{},{},{},{}", c.x, c.y, c.largura, c.altura)),
    );
    let resposta = hyprctl(&argumentos)?;
    if resposta.starts_with("ok") {
        Ok(())
    } else {
        Err(format!("o plugin respondeu: {resposta}"))
    }
}

pub fn limpar() {
    let _ = hyprctl(&["dicionario".into(), "limpar".into()]);
}
