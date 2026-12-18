//! Porte de `ds-verify.py`: a11y (axe), screenshots em breakpoints vs baselines e orçamento Lighthouse.
//! Browser via driver Node/Playwright por subprocesso (`ds_verify_driver.js` embutido; `KF_DS_DRIVER` substitui-o).

use crate::core::{folhas, obter_grupo, px, resolver};
use crate::pyfmt::{dumps_indent1, pyfloat, splitlines};
use crate::{uso, Args, Saida};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

const GRAVES: [&str; 2] = ["serious", "critical"];
const LIMIAR_DEFEITO: f64 = 0.01;
const BP_FALLBACK: [(&str, i64); 3] = [("sm", 640), ("md", 768), ("xl", 1280)];
const DRIVER_EMB: &str = include_str!("../../../core/scripts/ds_verify_driver.js");
static NAO_ALFA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-zA-Z0-9]+").unwrap());

pub fn slug(rota: &str) -> String {
    let s = NAO_ALFA
        .replace_all(rota, "-")
        .trim_matches('-')
        .to_lowercase();
    if s.is_empty() {
        "home".into()
    } else {
        s
    }
}

// --- PNG ----------------------------------------------------------------------

fn ler_u32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// `(largura, altura, bytes por pixel, linhas desfiltradas)` de um PNG 8-bit sem interlace.
type Linhas = Vec<Vec<u8>>;

pub(crate) fn decodificar(dados: &[u8]) -> Result<(u32, u32, u32, Linhas), String> {
    if !dados.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("não é PNG".into());
    }
    let mut pos = 8usize;
    let mut idat: Vec<u8> = Vec::new();
    let mut ihdr = [0u8; 13];
    let mut tem_ihdr = false;
    while pos + 8 <= dados.len() {
        let n = ler_u32(&dados[pos..pos + 4]) as usize;
        let t = &dados[pos + 4..pos + 8];
        let ini = pos + 8;
        let fim = ini + n;
        if fim > dados.len() {
            break;
        }
        if t == b"IHDR" && n == 13 {
            ihdr.copy_from_slice(&dados[ini..fim]);
            tem_ihdr = true;
        } else if t == b"IDAT" {
            idat.extend_from_slice(&dados[ini..fim]);
        }
        pos = fim + 4;
    }
    if !tem_ihdr {
        return Err("não é PNG".into());
    }
    let w = ler_u32(&ihdr[0..4]);
    let h = ler_u32(&ihdr[4..8]);
    let prof = ihdr[8];
    let tipo = ihdr[9];
    let inter = ihdr[12];
    let bpp: u32 = match tipo {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 0,
    };
    if prof != 8 || inter != 0 || bpp == 0 {
        return Err("PNG não suportado (só 8-bit, sem interlace)".into());
    }
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&idat[..])
        .read_to_end(&mut raw)
        .map_err(|e| format!("IDAT ilegível: {e}"))?;
    let stride = (w * bpp) as usize;
    let mut linhas: Vec<Vec<u8>> = Vec::new();
    let mut ant = vec![0u8; stride];
    for y in 0..h as usize {
        let ini = y * (stride + 1);
        if ini >= raw.len() {
            return Err("IDAT truncado".into());
        }
        let f = raw[ini];
        let mut cur = raw[ini + 1..ini + 1 + stride].to_vec();
        for i in 0..stride {
            let a = if i >= bpp as usize {
                cur[i - bpp as usize]
            } else {
                0
            } as i32;
            let b = ant[i] as i32;
            let c = if i >= bpp as usize {
                ant[i - bpp as usize]
            } else {
                0
            } as i32;
            let pred = match f {
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => 0,
            };
            cur[i] = ((cur[i] as i32 + pred) & 255) as u8;
        }
        ant = cur.clone();
        linhas.push(cur);
    }
    Ok((w, h, bpp, linhas))
}

/// Fração de pixels diferentes entre dois PNG (1.0 se os tamanhos diferem).
pub(crate) fn diff_png(a: &[u8], b: &[u8], tolerancia: u8) -> Result<f64, String> {
    if a == b {
        return Ok(0.0);
    }
    let (wa, ha, bpa, la) = decodificar(a)?;
    let (wb, hb, bpb, lb) = decodificar(b)?;
    if (wa, ha, bpa) != (wb, hb, bpb) {
        return Ok(1.0);
    }
    let mut dif = 0u64;
    for (ra, rb) in la.iter().zip(&lb) {
        if ra == rb {
            continue;
        }
        for x in (0..ra.len()).step_by(bpa as usize) {
            if ra[x..x + bpa as usize]
                .iter()
                .zip(&rb[x..x + bpa as usize])
                .any(|(u, v)| (*u as i32 - *v as i32).abs() > tolerancia as i32)
            {
                dif += 1;
            }
        }
    }
    Ok(dif as f64 / (wa as f64 * ha as f64))
}

fn round4(x: f64) -> f64 {
    format!("{x:.4}").parse::<f64>().unwrap_or(x)
}

fn pct(x: f64) -> String {
    format!("{:.2}%", x * 100.0)
}

/// `str(número)`: inteiros crus, floats pelo `repr` do Python.
fn num_py(v: &Value) -> String {
    match (v.as_i64(), v.as_u64()) {
        (Some(i), _) => i.to_string(),
        (None, Some(u)) => u.to_string(),
        _ => pyfloat(v.as_f64().unwrap_or(0.0)),
    }
}

// --- config e browser ---------------------------------------------------------

fn texto_sem_bom(b: &[u8]) -> Option<&str> {
    let s = std::str::from_utf8(b).ok()?;
    Some(s.strip_prefix('\u{feff}').unwrap_or(s))
}

pub(crate) fn carregar_config(repo: &Path) -> Option<Value> {
    let bytes = std::fs::read(repo.join("kaizen.config.json")).ok()?;
    let cfg: Value = serde_json::from_str(texto_sem_bom(&bytes)?).ok()?;
    let d = cfg.get("design")?.as_object()?;
    let url = d.get("url")?.as_str()?;
    if url.is_empty() {
        return None;
    }
    let rotas = d.get("rotas")?.as_array()?;
    if rotas.is_empty()
        || !rotas
            .iter()
            .all(|r| r.as_str().is_some_and(|s| s.starts_with('/')))
    {
        return None;
    }
    Some(Value::Object(d.clone()))
}

/// 3 breakpoints `{nome: largura px}`: `design.breakpoints`, senão sm/md/xl de `design/tokens.json`, senão fallback.
pub(crate) fn breakpoints(repo: &Path, cfg: &Value) -> Vec<(String, i64)> {
    if let Some(bp) = cfg.get("breakpoints").and_then(|b| b.as_object()) {
        if !bp.is_empty() {
            return bp
                .iter()
                .take(3)
                .filter(|(_, v)| v.is_i64())
                .filter_map(|(k, v)| v.as_i64().filter(|n| *n > 0).map(|n| (k.clone(), n)))
                .collect();
        }
    }
    let tokens: Value = match std::fs::read(repo.join("design").join("tokens.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    {
        Some(t) => t,
        None => {
            return BP_FALLBACK
                .iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect()
        }
    };
    let base = obter_grupo(&tokens, "breakpoint")
        .cloned()
        .unwrap_or(Value::Null);
    let mut folhas_out = Vec::new();
    folhas(&base, &["breakpoint".to_string()], None, &mut folhas_out);
    let mut mapa: Vec<(String, i64)> = Vec::new();
    for (caminho, _, tok) in &folhas_out {
        let Some(valor) = tok.get("$value") else {
            continue;
        };
        let Ok(resolvido) = resolver(valor, &tokens, &[]) else {
            continue;
        };
        let Some(p) = px(&resolvido) else {
            return BP_FALLBACK
                .iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect();
        };
        let chave = caminho.last().cloned().unwrap_or_default();
        mapa.push((chave, p as i64));
    }
    let escolha: Vec<(String, i64)> = BP_FALLBACK
        .iter()
        .filter_map(|(k, _)| {
            mapa.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| (k.to_string(), *v))
        })
        .collect();
    if escolha.len() == 3 {
        return escolha;
    }
    BP_FALLBACK
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect()
}

/// URL local alcançável (GET HTTP/1.0 com prazo de 2 s; qualquer resposta < 400 conta).
pub(crate) fn no_ar(url: &str) -> bool {
    let Some(resto) = url.strip_prefix("http://") else {
        return false;
    };
    let (hostport, path) = match resto.find('/') {
        Some(i) => (&resto[..i], &resto[i..]),
        None => (resto, "/"),
    };
    if hostport.is_empty() {
        return false;
    }
    let hp = if hostport.contains(':') {
        hostport.to_string()
    } else {
        format!("{hostport}:80")
    };
    let Ok(mut it) = hp.to_socket_addrs() else {
        return false;
    };
    let Some(addr) = it.next() else { return false };
    let Ok(mut sock) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
        return false;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET {path} HTTP/1.0\r\nHost: {hostport}\r\n\r\n");
    if sock.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut resp = Vec::new();
    if sock.read_to_end(&mut resp).is_err() {
        return false;
    }
    let cab = String::from_utf8_lossy(&resp);
    let Some(status) = cab
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u32>().ok())
    else {
        return false;
    };
    status < 400
}

fn which(nome: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(nome))
            .find(|c| c.is_file())
    })
}

fn arrancar(cfg: &Value, repo: &Path) -> Result<Option<Child>, String> {
    let url = cfg.get("url").and_then(|u| u.as_str()).unwrap_or("");
    if no_ar(url) {
        return Ok(None);
    }
    let Some(cmd) = cfg
        .get("startCmd")
        .and_then(|c| c.as_str())
        .filter(|c| !c.is_empty())
    else {
        return Ok(None);
    };
    let mut proc = Command::new("sh");
    proc.arg("-c")
        .arg(cmd)
        .current_dir(repo)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            proc.pre_exec(|| {
                libc_setsid();
                Ok(())
            });
        }
    }
    let mut child = proc
        .spawn()
        .map_err(|e| format!("falha ao lançar startCmd: {e}"))?;
    let prazo = cfg
        .get("startTimeout")
        .and_then(|t| t.as_i64())
        .unwrap_or(60);
    let fim = Instant::now() + Duration::from_secs(prazo as u64);
    while Instant::now() < fim {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if no_ar(url) {
            return Ok(Some(child));
        }
        thread::sleep(Duration::from_millis(500));
    }
    parar(&mut child);
    Err("o app não respondeu em `design.url` a tempo".into())
}

#[cfg(unix)]
fn libc_setsid() {
    unsafe extern "C" {
        fn setsid() -> i64;
    }
    unsafe {
        setsid();
    }
}

fn parar(child: &mut Child) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    #[cfg(unix)]
    {
        let pid = child.id() as i64;
        let r = Command::new("kill")
            .args(["-TERM", &format!("-{pid}")])
            .status();
        if !r.is_ok_and(|s| s.success()) {
            let _ = child.kill();
        }
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &child.id().to_string()])
            .status();
    }
    let _ = child.wait();
}

/// `(caminho, próprio)`: próprio = cópia temporária criada por nós (apagável); `KF_DS_DRIVER` nunca é apagado.
fn driver_path() -> (PathBuf, bool) {
    if let Ok(d) = std::env::var("KF_DS_DRIVER") {
        if !d.is_empty() {
            return (PathBuf::from(d), false);
        }
    }
    let nano = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp =
        std::env::temp_dir().join(format!("ds_verify_driver_{}_{nano}.js", std::process::id()));
    let _ = std::fs::write(&tmp, DRIVER_EMB);
    (tmp, true)
}

fn ultimo_200(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(200)..].iter().collect()
}

/// Corre o driver Node/Playwright do projeto-alvo; `{violacoes, screenshots}` ou `{semBrowser, motivo}`.
pub(crate) fn executar_browser(
    cfg: &Value,
    repo: &Path,
    destino: &Path,
    bps: &[(String, i64)],
) -> Value {
    let Some(node) = which("node") else {
        return json!({"semBrowser": true, "motivo": "node não encontrado"});
    };
    let proc = match arrancar(cfg, repo) {
        Ok(p) => p,
        Err(e) => return json!({"semBrowser": true, "motivo": e}),
    };
    let (driver, proprio) = driver_path();
    let url = cfg.get("url").and_then(|u| u.as_str()).unwrap_or("");
    let rotas: Vec<String> = cfg
        .get("rotas")
        .and_then(|r| r.as_array())
        .map(|rs| {
            rs.iter()
                .filter_map(|r| r.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut bp_map = Map::new();
    for (k, v) in bps {
        bp_map.insert(k.clone(), json!(v));
    }
    let mut slugs = Map::new();
    for r in &rotas {
        slugs.insert(r.clone(), json!(slug(r)));
    }
    let entrada = json!({"url": url, "rotas": rotas, "breakpoints": bp_map, "destino": destino.display().to_string(), "slugs": slugs});
    let timeout = cfg.get("timeout").and_then(|t| t.as_i64()).unwrap_or(300);
    let r = Command::new(&node)
        .arg(&driver)
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match r {
        Ok(c) => c,
        Err(e) => {
            parar_proc(proc);
            return json!({"semBrowser": true, "motivo": format!("falha ao lançar o driver: {e}")});
        }
    };
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(entrada.to_string().as_bytes());
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut so = Vec::new();
        let mut se = Vec::new();
        if let Some(mut s) = stdout {
            let _ = s.read_to_end(&mut so);
        }
        if let Some(mut s) = stderr {
            let _ = s.read_to_end(&mut se);
        }
        let _ = tx.send((so, se));
    });
    let (so, se) = match rx.recv_timeout(Duration::from_secs(timeout as u64)) {
        Ok(r) => r,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            parar_proc(proc);
            return json!({"semBrowser": true, "motivo": "driver excedeu o tempo"});
        }
    };
    let _ = child.wait();
    parar_proc(proc);
    if proprio {
        let _ = std::fs::remove_file(&driver);
    }
    let stdout = String::from_utf8_lossy(&so);
    let stderr = String::from_utf8_lossy(&se);
    let motivo = || {
        let fonte = if stderr.is_empty() {
            "driver sem saída"
        } else {
            &*stderr
        };
        ultimo_200(fonte.trim())
    };
    let linhas = splitlines(stdout.trim());
    let Some(ultima) = linhas.last() else {
        return json!({"semBrowser": true, "motivo": motivo()});
    };
    match serde_json::from_str(ultima) {
        Ok(v) => v,
        Err(_) => json!({"semBrowser": true, "motivo": motivo()}),
    }
}

fn parar_proc(mut proc: Option<Child>) {
    if let Some(c) = proc.as_mut() {
        parar(c);
    }
}

/// `[(rota, score)]` do orçamento Lighthouse; avisos devolvidos para stderr.
pub(crate) fn lighthouse(cfg: &Value) -> (Vec<(String, f64)>, Vec<String>) {
    let Some(lh) = cfg.get("lighthouse").and_then(|l| l.as_object()) else {
        return (Vec::new(), Vec::new());
    };
    let Some(cmd) = lh
        .get("cmd")
        .and_then(|c| c.as_str())
        .filter(|c| !c.is_empty())
    else {
        return (Vec::new(), Vec::new());
    };
    let url = cfg
        .get("url")
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .trim_end_matches('/');
    let timeout = lh.get("timeout").and_then(|t| t.as_i64()).unwrap_or(180);
    let rotas: Vec<String> = cfg
        .get("rotas")
        .and_then(|r| r.as_array())
        .map(|rs| {
            rs.iter()
                .filter_map(|r| r.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut saida = Vec::new();
    let mut avisos = Vec::new();
    for rota in &rotas {
        let cmd_rota = cmd.replace("{url}", &format!("{url}{rota}"));
        let aviso = || format!("aviso: Lighthouse não correu em {rota} (orçamento não verificado)");
        match correr_shell(&cmd_rota, timeout) {
            Some(stdout) => match serde_json::from_str::<Value>(&stdout) {
                Ok(v) => match v
                    .get("categories")
                    .and_then(|c| c.get("performance"))
                    .and_then(|p| p.get("score"))
                    .and_then(|s| s.as_f64())
                {
                    Some(score) => saida.push((rota.clone(), score)),
                    None => avisos.push(aviso()),
                },
                Err(_) => avisos.push(aviso()),
            },
            None => avisos.push(aviso()),
        }
    }
    (saida, avisos)
}

fn correr_shell(cmd: &str, timeout_s: i64) -> Option<String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut so = Vec::new();
        let mut se = Vec::new();
        let mut stdout = stdout;
        let _ = stdout.read_to_end(&mut so);
        if let Some(mut s) = stderr {
            let _ = s.read_to_end(&mut se);
        }
        let _ = tx.send((so, se));
    });
    let (so, _se) = rx
        .recv_timeout(Duration::from_secs(timeout_s as u64))
        .ok()?;
    let _ = child.wait();
    Some(String::from_utf8_lossy(&so).into_owned())
}

// --- verificação --------------------------------------------------------------

fn nodes_txt(v: &Value) -> String {
    match v.get("nodes") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => "?".into(),
    }
}

/// Compara `res` (saída do browser) com as baselines; devolve (problemas, relatório).
pub fn verificar(
    repo: &Path,
    cfg: &Value,
    res: &Value,
    atualizar: bool,
    limiar: f64,
) -> Result<(Vec<String>, Value, Vec<String>), String> {
    let base = repo.join("design").join("baselines");
    let mut problemas: Vec<String> = Vec::new();
    let mut diffs: Vec<Value> = Vec::new();
    let violacoes = res
        .get("violacoes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for v in &violacoes {
        let impact = v.get("impact").and_then(|i| i.as_str()).unwrap_or("");
        if GRAVES.contains(&impact) {
            problemas.push(format!(
                "a11y {impact} {} em {} ({} nós)",
                v.get("id").and_then(|i| i.as_str()).unwrap_or(""),
                v.get("rota").and_then(|i| i.as_str()).unwrap_or(""),
                nodes_txt(v)
            ));
        }
    }
    let shots = res
        .get("screenshots")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();
    for s in &shots {
        let rota = s.get("rota").and_then(|i| i.as_str()).unwrap_or("");
        let bp = s.get("bp").and_then(|i| i.as_str()).unwrap_or("");
        let alvo = base.join(format!("{}-{}.png", slug(rota), bp));
        let ficheiro = PathBuf::from(s.get("ficheiro").and_then(|i| i.as_str()).unwrap_or(""));
        let novo = std::fs::read(&ficheiro).map_err(|e| format!("{}: {e}", ficheiro.display()))?;
        if atualizar {
            std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
            std::fs::write(&alvo, &novo).map_err(|e| format!("{}: {e}", alvo.display()))?;
            continue;
        }
        if !alvo.is_file() {
            problemas.push(format!(
                "sem baseline para {rota} @{bp} (rever e usar --atualizar-baselines)"
            ));
            continue;
        }
        let antigo = std::fs::read(&alvo).map_err(|e| format!("{}: {e}", alvo.display()))?;
        match diff_png(&antigo, &novo, 2) {
            Ok(d) => {
                diffs.push(json!({"rota": rota, "bp": bp, "diff": round4(d)}));
                if d > limiar {
                    problemas.push(format!(
                        "diff visual {} > {} em {rota} @{bp}",
                        pct(d),
                        pct(limiar)
                    ));
                }
            }
            Err(e) => problemas.push(format!("screenshot ilegível {rota} @{bp}: {e}")),
        }
    }
    let minimo_val = cfg
        .get("lighthouse")
        .and_then(|l| l.get("minPerformance"))
        .filter(|m| m.is_number())
        .cloned();
    let minimo = minimo_val.as_ref().and_then(|m| m.as_f64()).unwrap_or(0.8);
    let (perf, avisos) = lighthouse(cfg);
    let mut performance = Vec::new();
    for (r, sc) in &perf {
        performance.push(json!({"rota": r, "score": sc}));
        if *sc < minimo {
            let minimo_txt = match &minimo_val {
                Some(v) => num_py(v),
                None => pyfloat(0.8),
            };
            problemas.push(format!("performance {:.2} < {minimo_txt} em {r}", sc));
        }
    }
    let rel = json!({
        "ok": problemas.is_empty(),
        "problemas": problemas,
        "violacoes": violacoes,
        "diffs": diffs,
        "screenshots": shots.iter().map(|s| json!({"rota": s.get("rota").cloned().unwrap_or(Value::Null), "bp": s.get("bp").cloned().unwrap_or(Value::Null)})).collect::<Vec<_>>(),
        "performance": performance,
        "baselinesAtualizadas": atualizar,
    });
    Ok((problemas, rel, avisos))
}

fn registar_sp(sp: &Path, atualizar: bool, rel: &Value) -> std::io::Result<()> {
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M");
    let n_shots = rel
        .get("screenshots")
        .and_then(|s| s.as_array())
        .map(Vec::len)
        .unwrap_or(0);
    let n_prob = rel
        .get("problemas")
        .and_then(|s| s.as_array())
        .map(Vec::len)
        .unwrap_or(0);
    let corpo = if atualizar {
        format!("baselines atualizadas ({n_shots} screenshots) por flag explícita")
    } else if rel.get("ok").and_then(|o| o.as_bool()).unwrap_or(false) {
        "verde".into()
    } else {
        format!("vermelho ({n_prob} problema(s))")
    };
    let linha = format!("- ds-verify {ts}: {corpo}");
    let texto = std::fs::read_to_string(sp)?;
    let mut texto = texto;
    if !texto.contains("## Design") {
        texto = format!("{}\n\n## Design\n", texto.trim_end_matches('\n'));
    }
    std::fs::write(sp, format!("{}\n{linha}\n", texto.trim_end_matches('\n')))
}

pub fn run_verify(args: &[String]) -> Saida {
    let a: Args = match crate::parse(
        args,
        0,
        &["--dir", "--sp", "--prova"],
        &["--atualizar-baselines"],
    ) {
        Ok(a) => a,
        Err(e) => return uso(e),
    };
    let repo = PathBuf::from(a.get("--dir").unwrap_or("."));
    let Some(cfg) = carregar_config(&repo) else {
        return (
            String::new(),
            "erro: falta `design` {url, rotas[]} em kaizen.config.json\n".into(),
            2,
        );
    };
    let bps = breakpoints(&repo, &cfg);
    let limiar = cfg
        .get("limiarDiff")
        .filter(|v| v.is_number() && !v.is_boolean())
        .and_then(|v| v.as_f64())
        .unwrap_or(LIMIAR_DEFEITO);
    let destino = repo.join("design").join(".verify");
    if let Err(e) = std::fs::create_dir_all(&destino) {
        return (
            String::new(),
            format!("erro: {}: {}\n", destino.display(), crate::strerror(&e)),
            2,
        );
    }
    let res = executar_browser(&cfg, &repo, &destino, &bps);
    if res
        .get("semBrowser")
        .and_then(|b| b.as_bool())
        .unwrap_or(false)
    {
        let motivo = match res.get("motivo") {
            Some(m) => m.as_str().unwrap_or("sem browser/Playwright/axe"),
            None => "sem browser/Playwright/axe",
        };
        return (
            String::new(),
            format!("aviso: UI não verificada ({motivo}); instalar playwright e @axe-core/playwright no projeto-alvo\n"),
            3,
        );
    }
    let (problemas, rel, avisos) =
        match verificar(&repo, &cfg, &res, a.flag("--atualizar-baselines"), limiar) {
            Ok(r) => r,
            Err(e) => return (String::new(), format!("erro: {e}\n"), 1),
        };
    let relatorio = repo.join("design").join("relatorio.json");
    if let Err(e) = std::fs::write(&relatorio, dumps_indent1(&rel)) {
        return (
            String::new(),
            format!("erro: {}: {}\n", relatorio.display(), crate::strerror(&e)),
            1,
        );
    }
    if let Some(prova) = a.get("--prova").filter(|p| !p.is_empty()) {
        let prova = Path::new(prova);
        let copiar = std::fs::create_dir_all(prova)
            .and_then(|()| std::fs::copy(&relatorio, prova.join("relatorio.json")).map(|_| ()));
        if let Err(e) = copiar {
            return (String::new(), format!("erro: {}\n", crate::strerror(&e)), 1);
        }
        let shots = res
            .get("screenshots")
            .and_then(|s| s.as_array())
            .cloned()
            .unwrap_or_default();
        for s in &shots {
            let Some(f) = s.get("ficheiro").and_then(|f| f.as_str()) else {
                continue;
            };
            let f = Path::new(f);
            if let Some(nome) = f.file_name() {
                let _ = std::fs::copy(f, prova.join(nome));
            }
        }
    }
    if let Some(sp) = a.get("--sp") {
        if let Err(e) = registar_sp(Path::new(sp), a.flag("--atualizar-baselines"), &rel) {
            return (
                String::new(),
                format!("erro: {}: {}\n", sp, crate::strerror(&e)),
                1,
            );
        }
    }
    let mut out = String::new();
    for p in &problemas {
        out.push_str(p);
        out.push('\n');
    }
    let n_shots = rel
        .get("screenshots")
        .and_then(|s| s.as_array())
        .map(Vec::len)
        .unwrap_or(0);
    let n_viol = rel
        .get("violacoes")
        .and_then(|s| s.as_array())
        .map(Vec::len)
        .unwrap_or(0);
    let cab = if problemas.is_empty() {
        "ok".to_string()
    } else {
        format!("{} problema(s)", problemas.len())
    };
    out.push_str(&format!(
        "{cab}: {n_shots} screenshots, {n_viol} violações axe\n"
    ));
    let err: String = avisos.into_iter().map(|a| format!("{a}\n")).collect();
    (out, err, i32::from(!problemas.is_empty()))
}
#[cfg(test)]
mod testes {
    use super::*;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    fn chunk(out: &mut Vec<u8>, t: &[u8; 4], corpo: &[u8]) {
        out.extend((corpo.len() as u32).to_be_bytes());
        out.extend_from_slice(t);
        out.extend_from_slice(corpo);
        out.extend([0, 0, 0, 0]);
    }

    fn png_com_raw(w: u32, h: u32, raw: &[u8]) -> Vec<u8> {
        let mut idat = Vec::new();
        ZlibEncoder::new(&mut idat, flate2::Compression::default())
            .write_all(raw)
            .unwrap();
        let mut ihdr = w.to_be_bytes().to_vec();
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([8u8, 2, 0, 0, 0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &idat);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    fn png(w: u32, h: u32, cor: [u8; 3]) -> Vec<u8> {
        let mut raw = Vec::new();
        for _ in 0..h {
            raw.extend_from_slice(&[0]);
            for _ in 0..w {
                raw.extend_from_slice(&cor);
            }
        }
        png_com_raw(w, h, &raw)
    }

    #[test]
    fn verify_sem_browser_rc3_nunca_verde() {
        let d = std::env::temp_dir().join(format!("kf-ds-nobrowser-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("kaizen.config.json"),
            r#"{"design": {"url": "http://127.0.0.1:9/", "rotas": ["/"]}}"#,
        )
        .unwrap();
        let (out, err, rc) = run_verify(&["--dir".into(), d.to_string_lossy().into()]);
        assert_eq!(rc, 3, "sem browser nunca sai verde: out={out} err={err}");
        assert!(out.is_empty(), "nunca há saída de sucesso: {out}");
        assert!(err.contains("aviso"), "aviso esperado no stderr: {err}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn decodificar_rejeita_o_que_nao_e_png() {
        assert_eq!(decodificar(b"outra coisa").unwrap_err(), "não é PNG");
        let mut sem_ihdr = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut sem_ihdr, b"IEND", &[]);
        assert_eq!(decodificar(&sem_ihdr).unwrap_err(), "não é PNG");
        let mut ihdr16 = 2u32.to_be_bytes().to_vec();
        ihdr16.extend(2u32.to_be_bytes());
        ihdr16.extend([16u8, 2, 0, 0, 0]);
        let mut p = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut p, b"IHDR", &ihdr16);
        assert_eq!(
            decodificar(&p).unwrap_err(),
            "PNG não suportado (só 8-bit, sem interlace)"
        );
    }

    #[test]
    fn decodificar_desfiltra_todos_os_filtros() {
        // 2x1 RGB: (10,20,30) e (12,22,32); linha com filtro Sub (1)
        let sub = png_com_raw(2, 1, &[1, 10, 20, 30, 2, 2, 2]);
        let (w, h, bpp, linhas) = decodificar(&sub).unwrap();
        assert_eq!((w, h, bpp), (2, 1, 3));
        assert_eq!(linhas[0], vec![10, 20, 30, 12, 22, 32]);
        // Up (2) com linha anterior
        let up_raw = [0u8, 10, 20, 30, 12, 22, 32, 2, 2, 2, 2, 2, 2, 2];
        let up = png_com_raw(2, 2, &up_raw);
        let (_, _, _, linhas) = decodificar(&up).unwrap();
        assert_eq!(linhas[1], vec![12, 22, 32, 14, 24, 34]);
        // Average (3): (a+b)/2
        let avg_raw = [0u8, 10, 20, 30, 5, 5, 1, 3, 3, 0, 0, 0, 0, 0];
        let avg = png_com_raw(2, 2, &avg_raw);
        let (_, _, _, linhas) = decodificar(&avg).unwrap();
        assert_eq!(linhas[1][0], 10 / 2 + 3);
    }

    #[test]
    fn diff_png_casos() {
        let a = png(2, 2, [255, 0, 0]);
        assert_eq!(diff_png(&a, &a, 2).unwrap(), 0.0);
        let b = png(2, 2, [0, 255, 0]);
        assert_eq!(diff_png(&a, &b, 2).unwrap(), 1.0);
        let c = png(3, 2, [255, 0, 0]);
        assert_eq!(diff_png(&a, &c, 2).unwrap(), 1.0);
        // variação dentro da tolerância: um pixel com +1 em cada canal
        let mut raw = Vec::new();
        for _ in 0..2 {
            raw.push(0);
            raw.extend([255, 0, 0]);
            raw.extend([254, 0, 0]);
        }
        let quase = png_com_raw(2, 2, &raw);
        assert_eq!(diff_png(&a, &quase, 2).unwrap(), 0.0);
        assert_eq!(diff_png(&a, &quase, 0).unwrap(), 0.5);
    }

    #[test]
    fn slug_estilo_python() {
        assert_eq!(slug("/"), "home");
        assert_eq!(slug("/sobre"), "sobre");
        assert_eq!(slug("/a b--c!"), "a-b-c");
        assert_eq!(slug("/Olá-Mundo"), "ol-mundo");
    }

    #[test]
    fn round_e_pct() {
        assert_eq!(round4(0.123456), 0.1235);
        assert_eq!(pct(1.0), "100.00%");
        assert_eq!(pct(0.01), "1.00%");
        assert_eq!(num_py(&json!(1)), "1");
        assert_eq!(num_py(&json!(0.8)), "0.8");
    }

    #[test]
    fn carregar_config_valida_design() {
        let d = std::env::temp_dir().join("kf_ds_verify_cfg_test");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(carregar_config(&d).is_none());
        std::fs::write(
            d.join("kaizen.config.json"),
            r#"{"design": {"url": "http://x", "rotas": ["/"]}}"#,
        )
        .unwrap();
        assert!(carregar_config(&d).is_some());
        std::fs::write(
            d.join("kaizen.config.json"),
            "\u{feff}{\"design\": {\"url\": \"http://x\", \"rotas\": [\"/\"]}}",
        )
        .unwrap();
        assert!(carregar_config(&d).is_some());
        std::fs::write(
            d.join("kaizen.config.json"),
            r#"{"design": {"url": "", "rotas": ["/"]}}"#,
        )
        .unwrap();
        assert!(carregar_config(&d).is_none());
        std::fs::write(
            d.join("kaizen.config.json"),
            r#"{"design": {"url": "http://x", "rotas": ["sobre"]}}"#,
        )
        .unwrap();
        assert!(carregar_config(&d).is_none());
        std::fs::write(
            d.join("kaizen.config.json"),
            r#"{"design": {"url": "http://x", "rotas": []}}"#,
        )
        .unwrap();
        assert!(carregar_config(&d).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn breakpoints_fontes() {
        let d = std::env::temp_dir().join("kf_ds_verify_bp_test");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let cfg = json!({"breakpoints": {"sm": 320, "md": 480}});
        assert_eq!(
            breakpoints(&d, &cfg),
            vec![("sm".into(), 320), ("md".into(), 480)]
        );
        let cfg = json!({});
        assert_eq!(
            breakpoints(&d, &cfg),
            vec![("sm".into(), 640), ("md".into(), 768), ("xl".into(), 1280)]
        );
        std::fs::create_dir_all(d.join("design")).unwrap();
        std::fs::write(
            d.join("design").join("tokens.json"),
            r#"{"breakpoint": {"sm": {"$type": "dimension", "$value": "320px"}, "md": {"$type": "dimension", "$value": "480px"}, "xl": {"$type": "dimension", "$value": "960px"}, "lg": {"$type": "dimension", "$value": "800px"}}}"#,
        )
        .unwrap();
        assert_eq!(
            breakpoints(&d, &cfg),
            vec![("sm".into(), 320), ("md".into(), 480), ("xl".into(), 960)]
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
