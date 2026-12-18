//! Porte de `core/scripts/herdr_ops.py`: único sítio que fala com a CLI `herdr` (contrato em `docs/contratos-orquestracao.md`).
//!
//! Biblioteca (sem CLI): o executor é injetável (`Exec`), como o `run` do Python, para testar com um herdr falso.

use crate::proc;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub const ESTADOS: [&str; 5] = ["idle", "working", "blocked", "done", "unknown"];

/// Erro devolvido pelo herdr (`code` do JSON), `sem_herdr` ou `resposta_vazia`.
#[derive(Debug, PartialEq)]
pub struct HerdrErro {
    pub code: String,
    pub msg: String,
}

impl HerdrErro {
    fn novo(code: &str, msg: &str) -> Self {
        Self {
            code: code.into(),
            msg: msg.into(),
        }
    }
}

impl std::fmt::Display for HerdrErro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.msg.is_empty() {
            write!(f, "{}", self.code)
        } else {
            write!(f, "{}: {}", self.code, self.msg)
        }
    }
}

pub struct Resp {
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Corre `herdr <argv>`; `Err` = não arrancou.
pub trait Exec {
    fn exec(&self, argv: &[String]) -> Result<Resp, String>;
}

pub struct Real;

impl Exec for Real {
    fn exec(&self, argv: &[String]) -> Result<Resp, String> {
        let mut v: Vec<&str> = vec!["herdr"];
        v.extend(argv.iter().map(String::as_str));
        let scrubbed = kf_core::env_scrub::scrubbed_names();
        let remove: Vec<&str> = scrubbed.iter().map(String::as_str).collect();
        let s = proc::run_full(&v, None, &[], &remove, None, Duration::from_secs(120))?;
        Ok(Resp {
            rc: s.rc,
            stdout: s.stdout,
            stderr: s.stderr,
        })
    }
}

/// `shlex.quote` do Python.
pub(crate) fn shquote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c))
    {
        return s.into();
    }
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

pub(crate) fn shjoin<S: AsRef<str>>(v: &[S]) -> String {
    v.iter()
        .map(|s| shquote(s.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn str_de<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).filter(|x| !x.is_empty())
}

pub struct HerdrOps<E: Exec> {
    pub exec: E,
}

impl<E: Exec> HerdrOps<E> {
    pub fn new(exec: E) -> Self {
        Self { exec }
    }

    // --- base -----------------------------------------------------------------------------------------
    /// `result` do JSON do herdr (objeto vazio se não responde ou devolve erro).
    pub fn json(&self, argv: &[&str]) -> Value {
        let Ok(r) = self.exec.exec(&s(argv)) else {
            return Value::Object(Default::default());
        };
        let txt = if r.stdout.is_empty() { "{}" } else { &r.stdout };
        match serde_json::from_str::<Value>(txt) {
            Ok(d) => match d.get("result") {
                Some(x)
                    if !x.is_null() && x != &Value::Bool(false) && x != &serde_json::json!({}) =>
                {
                    x.clone()
                }
                _ => Value::Object(Default::default()),
            },
            Err(_) => Value::Object(Default::default()),
        }
    }

    /// Como `json`, mas devolve `HerdrErro` com o `code` do herdr (agent_blocked, agent_not_found, timeout...).
    pub(crate) fn json_estrito(&self, argv: &[&str]) -> Result<Value, HerdrErro> {
        let r = self
            .exec
            .exec(&s(argv))
            .map_err(|e| HerdrErro::novo("sem_herdr", &e))?;
        for txt in [&r.stdout, &r.stderr] {
            let Ok(d) = serde_json::from_str::<Value>(txt) else {
                continue;
            };
            if let Some(e) = d
                .get("error")
                .filter(|e| !e.is_null() && *e != &serde_json::json!({}))
            {
                return Err(HerdrErro::novo(
                    e.get("code").and_then(Value::as_str).unwrap_or("erro"),
                    e.get("message").and_then(Value::as_str).unwrap_or(""),
                ));
            }
            if let Some(res) = d.get("result") {
                return Ok(if res.is_null() {
                    Value::Object(Default::default())
                } else {
                    res.clone()
                });
            }
        }
        Err(HerdrErro::novo("resposta_vazia", r.stderr.trim()))
    }

    pub fn out(&self, argv: &[&str]) -> Result<String, String> {
        let r = self.exec.exec(&s(argv))?;
        if r.rc != 0 {
            let cab = argv.iter().take(2).copied().collect::<Vec<_>>().join(" ");
            return Err(format!("herdr {cab} rc={}: {}", r.rc, r.stderr.trim()));
        }
        Ok(r.stdout)
    }

    // --- painéis, workspaces e tabs -----------------------------------------------------------------
    pub fn paineis(&self) -> Vec<Value> {
        self.json(&["pane", "list"])
            .get("panes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    /// (nº de panes na tab do pane `origem`, workspace) ou None se a origem não aparece em `pane list`.
    pub(crate) fn panes_da_tab(&self, origem: &str) -> Option<(usize, Option<String>)> {
        let paineis = self.paineis();
        let o = paineis
            .iter()
            .find(|p| str_de(p, "pane_id") == Some(origem))?;
        let tab = str_de(o, "tab_id")?;
        let n = paineis
            .iter()
            .filter(|p| str_de(p, "tab_id") == Some(tab))
            .count();
        Some((n, str_de(o, "workspace_id").map(String::from)))
    }

    /// Repo de código do `projeto`: `<SB_CODE_ROOT, defeito ~/Documents/code>/<projeto>` se for diretório.
    pub(crate) fn repo_do_projeto(projeto: &str) -> Option<String> {
        if projeto.is_empty() || projeto.contains('/') || projeto.starts_with('.') {
            return None;
        }
        let env = std::env::var("SB_CODE_ROOT").unwrap_or_default();
        let raiz = if env.trim().is_empty() {
            let home = std::env::var("HOME").unwrap_or_default();
            Path::new(&home).join("Documents/code")
        } else {
            let t = env.trim();
            match t.strip_prefix("~/") {
                Some(r) => Path::new(&std::env::var("HOME").unwrap_or_default()).join(r),
                None => Path::new(t).to_path_buf(),
            }
        }
        .join(projeto);
        raiz.is_dir().then(|| raiz.to_string_lossy().into_owned())
    }

    /// Raiz do repo principal de `cwd` (uma worktree resolve para o checkout principal); None fora de um repo.
    pub(crate) fn raiz_repo(cwd: &str) -> Option<String> {
        let r = proc::run(
            &[
                "git",
                "-C",
                cwd,
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
            ],
            None,
            Duration::from_secs(10),
        )
        .ok()?;
        let comum = r.stdout.trim().to_string();
        if r.rc != 0 || comum.is_empty() {
            return None;
        }
        let c = comum.trim_end_matches('/');
        Some(if c.rsplit('/').next() == Some(".git") {
            c.rsplit_once('/').map(|x| x.0).unwrap_or("").to_string()
        } else {
            comum
        })
    }

    /// (workspace_id, root_pane): reutiliza o workspace com label = nome do repo ou cria-o.
    pub(crate) fn workspace_para(
        &self,
        cwd: &str,
        projeto: Option<&str>,
    ) -> (Option<String>, Option<String>) {
        let raiz = projeto
            .and_then(Self::repo_do_projeto)
            .or_else(|| Self::raiz_repo(cwd))
            .unwrap_or_else(|| cwd.to_string());
        let nome = raiz
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .filter(|x| !x.is_empty())
            .unwrap_or(&raiz)
            .to_string();
        let lista = self.json(&["workspace", "list"]);
        let ws = lista
            .get("workspaces")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find_map(|w| {
                (str_de(w, "label") == Some(nome.as_str()))
                    .then(|| str_de(w, "workspace_id").map(String::from))
                    .flatten()
            });
        if ws.is_some() {
            return (ws, None);
        }
        let res = self.json(&[
            "workspace",
            "create",
            "--cwd",
            &raiz,
            "--label",
            &nome,
            "--no-focus",
        ]);
        let g = |a: &str, b: &str| res.get(a).and_then(|x| str_de(x, b)).map(String::from);
        (g("workspace", "workspace_id"), g("root_pane", "pane_id"))
    }

    /// Id de um painel novo (workspace do projeto, split ou tab); None se o herdr não devolveu id. Não corre comando.
    pub fn painel_novo(
        &self,
        cwd: &str,
        projeto: Option<&str>,
        max_panes: usize,
        workspace_por_projeto: bool,
        origem: Option<&str>,
    ) -> Option<String> {
        let (n, ws_origem) = match origem.and_then(|o| self.panes_da_tab(o)) {
            Some((n, w)) => (Some(n), w),
            None => (None, None),
        };
        let (ws, pane) = if workspace_por_projeto {
            self.workspace_para(cwd, projeto)
        } else {
            (None, None)
        };
        if pane.is_some() {
            return pane;
        }
        if let (Some(n), Some(o)) = (n, origem) {
            if n < max_panes && (ws.is_none() || ws == ws_origem) {
                let res = self.json(&[
                    "pane",
                    "split",
                    o,
                    "--direction",
                    "right",
                    "--cwd",
                    cwd,
                    "--no-focus",
                ]);
                return res
                    .get("pane")
                    .and_then(|p| str_de(p, "pane_id"))
                    .map(String::from);
            }
        }
        let ws = ws.or(ws_origem);
        let mut argv = vec!["tab", "create"];
        if let Some(w) = ws.as_deref() {
            argv.extend(["--workspace", w]);
        }
        argv.extend(["--cwd", cwd, "--no-focus"]);
        self.json(&argv)
            .get("root_pane")
            .and_then(|p| str_de(p, "pane_id"))
            .map(String::from)
    }

    /// `exec <cmd>` no painel (fecha quando o comando acaba).
    pub fn correr(&self, pane: &str, cmd: &[&str]) -> Result<(), String> {
        self.out(&["pane", "run", pane, &format!("exec {}", shjoin(cmd))])
            .map(|_| ())
    }

    /// Lança o agente no painel com cwd certo: `cd <cwd> && command claude ...`.
    pub fn lancar_agente(&self, pane: &str, cwd: &str, cmd: &[&str]) -> Result<(), String> {
        self.out(&[
            "pane",
            "run",
            pane,
            &format!("cd {} && command {}", shquote(cwd), shjoin(cmd)),
        ])
        .map(|_| ())
    }

    fn ignora(&self, argv: &[&str]) {
        let _ = self.exec.exec(&s(argv));
    }

        #[cfg(test)]
    pub(crate) fn renomear_agente(&self, pane: &str, nome: &str) {
        self.ignora(&["agent", "rename", pane, nome]);
    }

    pub fn metadata(&self, pane: &str, fonte: &str, titulo: &str) {
        self.ignora(&[
            "pane",
            "report-metadata",
            "--source",
            fonte,
            "--title",
            titulo,
            pane,
        ]);
    }

        #[cfg(test)]
    pub(crate) fn workspace_do_pane(&self, pane: &str) -> Option<String> {
        self.paineis()
            .iter()
            .find(|p| str_de(p, "pane_id") == Some(pane))
            .and_then(|p| str_de(p, "workspace_id"))
            .map(String::from)
    }

        #[cfg(test)]
    pub(crate) fn workspace_metadata(&self, workspace: &str, fonte: &str, texto: &str) {
        self.ignora(&[
            "workspace",
            "report-metadata",
            "--source",
            fonte,
            "--token",
            &format!("fila={texto}"),
            workspace,
        ]);
    }

        #[cfg(test)]
    pub(crate) fn foco_tab(&self, tab: &str) {
        self.ignora(&["tab", "focus", tab]);
    }

    pub fn fechar(&self, pane: &str) {
        self.ignora(&["pane", "close", pane]);
    }

    pub fn ecra(&self, pane: &str) -> String {
        self.exec
            .exec(&s(&["pane", "read", pane, "--source", "visible"]))
            .map(|r| r.stdout)
            .unwrap_or_default()
    }

    // --- agente ---------------------------------------------------------------------------------------
    /// `agent_id` por `pane_id` do `agent list`.
    pub(crate) fn agentes(&self) -> Vec<(String, Value)> {
        let r = self.json(&["agent", "list"]);
        r.get("agents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|a| str_de(a, "pane_id").map(|p| (p.to_string(), a.clone())))
            .collect()
    }

    /// `agent_status` do agente no painel; `unknown` se não detetado.
    pub fn estado(&self, pane: &str) -> String {
        self.agentes()
            .iter()
            .rev()
            .find(|(p, _)| p == pane)
            .and_then(|(_, a)| str_de(a, "agent_status").map(String::from))
            .unwrap_or_else(|| "unknown".into())
    }

    fn com_espera(base: Vec<&str>, ate: &[&str], timeout_ms: Option<u64>) -> Vec<String> {
        let mut argv: Vec<String> = base.iter().map(|x| x.to_string()).collect();
        for st in ate {
            argv.extend(["--until".to_string(), st.to_string()]);
        }
        if let Some(t) = timeout_ms.filter(|t| *t > 0) {
            argv.extend(["--timeout".to_string(), t.to_string()]);
        }
        argv
    }

    fn agente_de(&self, argv: &[String]) -> Result<Value, HerdrErro> {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        Ok(self
            .json_estrito(&a)?
            .get("agent")
            .filter(|x| !x.is_null())
            .cloned()
            .unwrap_or_else(|| Value::Object(Default::default())))
    }

    /// `agent wait`: devolve o agent no estado pedido; `HerdrErro(timeout...)` se não.
    pub fn esperar(
        &self,
        alvo: &str,
        ate: &[&str],
        timeout_ms: Option<u64>,
    ) -> Result<Value, HerdrErro> {
        let argv = Self::com_espera(vec!["agent", "wait", alvo], ate, timeout_ms);
        self.agente_de(&argv)
    }

    /// `agent prompt`: envia o texto; com `esperar` bloqueia até ao estado.
    pub fn prompt(
        &self,
        alvo: &str,
        texto: &str,
        esperar: bool,
        ate: &[&str],
        timeout_ms: Option<u64>,
    ) -> Result<Value, HerdrErro> {
        let mut base = vec!["agent", "prompt", alvo, texto];
        if esperar {
            base.push("--wait");
        }
        let argv = Self::com_espera(base, ate, timeout_ms);
        self.agente_de(&argv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Herdr falso: respostas por prefixo de argv; regista as chamadas.
    struct Falso {
        respostas: Vec<(&'static str, &'static str)>,
        chamadas: RefCell<Vec<Vec<String>>>,
    }

    impl Falso {
        fn novo(respostas: Vec<(&'static str, &'static str)>) -> Self {
            Self {
                respostas,
                chamadas: RefCell::new(vec![]),
            }
        }
    }

    impl Exec for Falso {
        fn exec(&self, argv: &[String]) -> Result<Resp, String> {
            self.chamadas.borrow_mut().push(argv.to_vec());
            let chave = argv.join(" ");
            let out = self
                .respostas
                .iter()
                .find(|(p, _)| chave.starts_with(p))
                .map(|(_, r)| *r)
                .unwrap_or("");
            let rc = i32::from(out.contains("\"error\""));
            Ok(Resp {
                rc,
                stdout: out.into(),
                stderr: String::new(),
            })
        }
    }

    #[test]
    fn shlex_como_python() {
        assert_eq!(shquote("a b"), "'a b'");
        assert_eq!(shquote("it's"), "'it'\"'\"'s'");
        assert_eq!(shquote(""), "''");
        assert_eq!(shquote("/x/y-z.c"), "/x/y-z.c");
    }

    #[test]
    fn lancar_agente_usa_cd_e_command() {
        let h = HerdrOps::new(Falso::novo(vec![]));
        h.lancar_agente("w:p1", "/tmp/a b", &["claude", "--x"])
            .unwrap();
        assert_eq!(
            h.exec.chamadas.borrow()[0],
            ["pane", "run", "w:p1", "cd '/tmp/a b' && command claude --x"]
        );
    }

    #[test]
    fn estado_unknown_sem_agente() {
        let h = HerdrOps::new(Falso::novo(vec![(
            "agent list",
            r#"{"result":{"agents":[]}}"#,
        )]));
        assert_eq!(h.estado("p1"), "unknown");
        let h = HerdrOps::new(Falso::novo(vec![(
            "agent list",
            r#"{"result":{"agents":[{"pane_id":"p1","agent_status":"working"}]}}"#,
        )]));
        assert_eq!(h.estado("p1"), "working");
    }

    #[test]
    fn prompt_blocked_levanta_codigo() {
        let h = HerdrOps::new(Falso::novo(vec![(
            "agent prompt",
            r#"{"error":{"code":"agent_blocked","message":"x"}}"#,
        )]));
        let e = h
            .prompt("p1", "oi", true, &["idle"], Some(500))
            .unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.to_string().as_str()),
            ("agent_blocked", "agent_blocked: x")
        );
        assert_eq!(
            h.exec.chamadas.borrow()[0],
            [
                "agent",
                "prompt",
                "p1",
                "oi",
                "--wait",
                "--until",
                "idle",
                "--timeout",
                "500"
            ]
        );
    }

    #[test]
    fn prompt_devolve_agent() {
        let h = HerdrOps::new(Falso::novo(vec![(
            "agent wait",
            r#"{"result":{"agent":{"agent_status":"idle"}}}"#,
        )]));
        assert_eq!(h.esperar("p1", &[], None).unwrap()["agent_status"], "idle");
    }

    #[test]
    fn resposta_vazia() {
        let h = HerdrOps::new(Falso::novo(vec![]));
        assert_eq!(
            h.esperar("p1", &[], None).unwrap_err().code,
            "resposta_vazia"
        );
    }

    #[test]
    fn painel_novo_cria_workspace_e_devolve_root_pane() {
        let h = HerdrOps::new(Falso::novo(vec![
            ("workspace list", r#"{"result":{"workspaces":[]}}"#),
            (
                "workspace create",
                r#"{"result":{"workspace":{"workspace_id":"w1"},"root_pane":{"pane_id":"w1:p1"}}}"#,
            ),
        ]));
        assert_eq!(
            h.painel_novo("/tmp/nao-repo-xyz", None, 2, true, None),
            Some("w1:p1".into())
        );
    }

    #[test]
    fn painel_novo_sem_id_devolve_none() {
        let h = HerdrOps::new(Falso::novo(vec![]));
        assert_eq!(
            h.painel_novo("/tmp/nao-repo-xyz", None, 2, false, None),
            None
        );
    }

    #[test]
    fn painel_novo_split_quando_cabe() {
        let h = HerdrOps::new(Falso::novo(vec![
            (
                "pane list",
                r#"{"result":{"panes":[{"pane_id":"w1:p1","tab_id":"t1","workspace_id":"w1"}]}}"#,
            ),
            ("pane split", r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#),
        ]));
        assert_eq!(
            h.painel_novo("/tmp/x", None, 2, false, Some("w1:p1")),
            Some("w1:p2".into())
        );
    }

    #[test]
    fn workspace_do_pane_e_out_erro() {
        let h = HerdrOps::new(Falso::novo(vec![(
            "pane list",
            r#"{"result":{"panes":[{"pane_id":"p1","workspace_id":"w9"}]}}"#,
        )]));
        assert_eq!(h.workspace_do_pane("p1"), Some("w9".into()));
        assert_eq!(h.workspace_do_pane("zz"), None);
    }
}
