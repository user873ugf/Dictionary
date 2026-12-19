//! Servidor local do LanguageTool: um processo Java que escuta só em
//! 127.0.0.1, numa porta livre, e responde à API `/v2/check`.

use std::fs::File;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::install::Install;
use crate::model::{CheckResult, LanguageInfo, parse_check, parse_languages};

/// Memória máxima do Java. Inglês e português juntos ficam bem abaixo disso;
/// mais idiomas abertos ao mesmo tempo usam mais.
pub const DEFAULT_MAX_MEMORY_MB: u32 = 1024;

/// O que mandar ao `/v2/check`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckRequest {
    pub text: String,
    /// Variante ("pt-BR", "en-US"); `None` detecta o idioma.
    pub language: Option<String>,
    /// Variantes preferidas na detecção ("pt-BR", "en-US").
    pub preferred_variants: Vec<String>,
    /// Idioma nativo de quem escreve: liga as regras de "falsos amigos"
    /// (ex.: "pretend" usado como "pretender") ao corrigir inglês.
    pub mother_tongue: Option<String>,
    /// Modo rigoroso (`level=picky`): mais regras de estilo e tipografia.
    pub picky: bool,
    /// Regras desligadas pelo usuário.
    pub disabled_rules: Vec<String>,
}

impl CheckRequest {
    /// Parâmetros do formulário, na ordem.
    pub fn form(&self) -> Vec<(&'static str, String)> {
        let mut form = vec![("text", self.text.clone())];
        match &self.language {
            Some(lang) => form.push(("language", lang.clone())),
            None => {
                form.push(("language", "auto".into()));
                if !self.preferred_variants.is_empty() {
                    form.push(("preferredVariants", self.preferred_variants.join(",")));
                }
            }
        }
        if let Some(m) = &self.mother_tongue {
            form.push(("motherTongue", m.clone()));
        }
        if self.picky {
            form.push(("level", "picky".into()));
        }
        if !self.disabled_rules.is_empty() {
            form.push(("disabledRules", self.disabled_rules.join(",")));
        }
        form
    }
}

/// Java a usar: o do pacote, senão `JAVA_HOME`, senão o do `PATH`.
pub fn java_command(install: &Install) -> PathBuf {
    if let Some(java) = &install.java {
        return java.clone();
    }
    let name = if cfg!(windows) { "java.exe" } else { "java" };
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let java = PathBuf::from(home).join("bin").join(name);
        if java.is_file() {
            return java;
        }
    }
    PathBuf::from(name)
}

fn free_port() -> Result<u16, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("sem porta livre: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

pub struct Server {
    child: Mutex<Child>,
    port: u16,
    agent: ureq::Agent,
    log: Option<PathBuf>,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl Server {
    /// Abre o processo do servidor (sem esperar ficar pronto; veja
    /// [`Server::wait_ready`]). A saída do Java vai para `log`, se houver.
    pub fn spawn(
        install: &Install,
        max_memory_mb: u32,
        log: Option<&Path>,
    ) -> Result<Server, String> {
        let port = free_port()?;
        let java = java_command(install);
        let dir = install
            .server_jar
            .parent()
            .ok_or("caminho inválido do languagetool-server.jar")?;
        let mut cmd = Command::new(&java);
        cmd.current_dir(dir)
            .arg("-Xms32m")
            .arg(format!("-Xmx{max_memory_mb}m"))
            // Coleta de lixo simples: menos threads e menos memória parada.
            .arg("-XX:+UseSerialGC")
            .arg("-Dfile.encoding=UTF-8")
            .arg("-cp")
            .arg(&install.server_jar)
            .arg("org.languagetool.server.HTTPServer")
            .arg("--port")
            .arg(port.to_string())
            .stdin(Stdio::null());
        match log.and_then(|p| File::create(p).ok()) {
            Some(file) => {
                let err = file.try_clone().map_err(|e| e.to_string())?;
                cmd.stdout(file).stderr(err);
            }
            None => {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Sem janela de console para o Java.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!(
                    "Java não encontrado ({}). Instale o pacote do corretor de novo para baixar o Java junto.",
                    java.display()
                )
            } else {
                format!("não consegui abrir o Java ({}): {e}", java.display())
            }
        })?;
        #[cfg(windows)]
        let job = job::Job::kill_on_close(&child).ok();
        Ok(Server {
            child: Mutex::new(child),
            port,
            agent: local_agent(),
            log: log.map(Path::to_path_buf),
            #[cfg(windows)]
            _job: job,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// O processo ainda está rodando.
    pub fn is_running(&self) -> bool {
        matches!(self.child.lock().unwrap().try_wait(), Ok(None))
    }

    /// Fim do log do servidor, para mostrar quando algo dá errado.
    pub fn log_tail(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.log.as_ref()?).ok()?;
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let start = lines.len().saturating_sub(6);
        Some(lines[start..].join("\n")).filter(|s| !s.is_empty())
    }

    /// Espera o servidor responder (alguns segundos na primeira vez).
    pub fn wait_ready(&self, timeout: Duration) -> Result<(), String> {
        let start = Instant::now();
        loop {
            let exited = self.child.lock().unwrap().try_wait();
            if let Ok(Some(status)) = exited {
                let tail = self.log_tail().unwrap_or_default();
                return Err(
                    format!("o LanguageTool fechou ao iniciar ({status}).\n{tail}")
                        .trim()
                        .to_string(),
                );
            }
            if self.languages().is_ok() {
                return Ok(());
            }
            if start.elapsed() > timeout {
                return Err(format!(
                    "o LanguageTool não respondeu em {} s",
                    timeout.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    pub fn languages(&self) -> Result<Vec<LanguageInfo>, String> {
        let mut resp = self
            .agent
            .get(&self.url("/v2/languages"))
            .config()
            .timeout_global(Some(Duration::from_secs(2)))
            .build()
            .call()
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        parse_languages(&body)
    }

    pub fn check(&self, req: &CheckRequest) -> Result<CheckResult, String> {
        let mut resp = self
            .agent
            .post(&self.url("/v2/check"))
            .send_form(req.form())
            .map_err(|e| format!("o LanguageTool não respondeu: {e}"))?;
        let body = resp
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            // O LanguageTool explica o erro em texto ("Text exceeds…").
            let msg = body.lines().next().unwrap_or_default();
            return Err(format!(
                "o LanguageTool recusou o texto (HTTP {}): {msg}",
                resp.status()
            ));
        }
        parse_check(&body, &req.text, req.language.as_deref())
    }

    /// Fecha o servidor.
    pub fn stop(&self) {
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

fn local_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        // Só fala com 127.0.0.1: nunca passa por proxy.
        .proxy(None)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent()
}

/// No Windows, um "job object" fecha o Java junto com o app, mesmo se o
/// app travar ou for encerrado pelo Gerenciador de Tarefas.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows::core::PCWSTR;

    pub struct Job(HANDLE);

    // O handle só é usado para fechar o job.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn kill_on_close(child: &Child) -> windows::core::Result<Job> {
            unsafe {
                let handle = CreateJobObjectW(None, PCWSTR::null())?;
                let job = Job(handle);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )?;
                AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle()))?;
                Ok(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_uses_auto_detection_without_language() {
        let req = CheckRequest {
            text: "Eu vou a escola".into(),
            preferred_variants: vec!["pt-BR".into(), "en-US".into()],
            mother_tongue: Some("pt-BR".into()),
            ..Default::default()
        };
        let form = req.form();
        assert!(form.contains(&("language", "auto".into())));
        assert!(form.contains(&("preferredVariants", "pt-BR,en-US".into())));
        assert!(form.contains(&("motherTongue", "pt-BR".into())));
        assert!(!form.iter().any(|(k, _)| *k == "level"));
    }

    #[test]
    fn form_with_language_and_picky() {
        let req = CheckRequest {
            text: "x".into(),
            language: Some("en-GB".into()),
            preferred_variants: vec!["en-US".into()],
            picky: true,
            disabled_rules: vec!["A".into(), "B".into()],
            ..Default::default()
        };
        let form = req.form();
        assert!(form.contains(&("language", "en-GB".into())));
        assert!(!form.iter().any(|(k, _)| *k == "preferredVariants"));
        assert!(form.contains(&("level", "picky".into())));
        assert!(form.contains(&("disabledRules", "A,B".into())));
    }

    #[test]
    fn bundled_java_wins() {
        let install = Install {
            root: "lt".into(),
            server_jar: "lt/LanguageTool-6.6/languagetool-server.jar".into(),
            java: Some("lt/jre/bin/java".into()),
            version: None,
        };
        assert_eq!(java_command(&install), PathBuf::from("lt/jre/bin/java"));
    }
}
