//! Disco partilhado (porte de `core/scripts/sp_disco.py`): bloqueio entre processos, escrita atómica,
//! leitura tolerante de JSON e lock exclusivo por SP. Mesmo formato de ficheiros e mesma semântica que o Python:
//! `<path>.lock` (pid, O_CREAT|O_EXCL), `<lock>.rec`, `<raiz>/.kaizen/estado/<slug>.lock.json`, quarentena `.corrupt-*`.

use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const VERSAO: i64 = 1;
pub const LOCK_VELHO_S: f64 = 60.0;
pub const HEARTBEAT_VELHO_S: f64 = 90.0;
pub const HEARTBEAT_SEM_PID_S: f64 = 1800.0;
pub const PID_MAX: i64 = 2_147_483_647;

pub fn agora() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn pid_proprio() -> i64 {
    i64::from(std::process::id())
}

#[cfg(unix)]
pub fn pid_vivo(pid: i64) -> bool {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    if pid <= 0 || pid > PID_MAX {
        return false;
    }
    // SAFETY: sinal 0 só testa a existência do processo.
    if unsafe { kill(pid as i32, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() != Some(3) // ESRCH = não existe; EPERM = existe
}

#[cfg(windows)]
pub fn pid_vivo(pid: i64) -> bool {
    use std::ffi::c_void;
    extern "system" {
        fn OpenProcess(acesso: u32, herda: i32, pid: u32) -> *mut c_void;
        fn GetExitCodeProcess(h: *mut c_void, codigo: *mut u32) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }
    if pid <= 0 || pid > PID_MAX {
        return false;
    }
    // SAFETY: chamadas Win32 simples; o handle é fechado.
    unsafe {
        let h = OpenProcess(0x1000, 0, pid as u32);
        if h.is_null() {
            return GetLastError() == 5;
        }
        let mut c = 0u32;
        let ok = GetExitCodeProcess(h, &mut c) != 0 && c == 259;
        CloseHandle(h);
        ok
    }
}

fn idade_s(p: &Path) -> Option<f64> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    Some(
        SystemTime::now()
            .duration_since(m)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0),
    )
}

fn pid_do_lock(lock: &Path) -> Option<i64> {
    std::fs::read_to_string(lock).ok()?.trim().parse().ok()
}

fn lock_obsoleto(lock: &Path) -> Result<bool, String> {
    match pid_do_lock(lock) {
        Some(pid) => Ok(!pid_vivo(pid)),
        None => idade_s(lock)
            .map(|i| i > LOCK_VELHO_S)
            .ok_or_else(|| "lock desapareceu".to_string()),
    }
}

fn com_sufixo(p: &Path, sufixo: &str) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(sufixo);
    PathBuf::from(s)
}

/// Apaga o lock de um dono morto (uma recuperação de cada vez, via `<lock>.rec`); true se apagou.
fn recuperar(lock: &Path) -> bool {
    if !lock_obsoleto(lock).unwrap_or(false) {
        return false;
    }
    let guarda = com_sufixo(lock, ".rec");
    if OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&guarda)
        .is_err()
    {
        if idade_s(&guarda).is_some_and(|i| i > LOCK_VELHO_S) {
            let _ = std::fs::remove_file(&guarda);
        }
        return false;
    }
    let morto = match pid_do_lock(lock) {
        None => idade_s(lock).is_some_and(|i| i > LOCK_VELHO_S),
        Some(pid) => !pid_vivo(pid) && pid_do_lock(lock) == Some(pid),
    };
    if morto {
        let _ = std::fs::remove_file(lock);
    }
    let _ = std::fs::remove_file(&guarda);
    morto
}

/// Exclusão mútua entre processos sobre `path`: `<path>.lock` com o pid do dono, criado com O_CREAT|O_EXCL.
pub fn bloqueio<T>(path: &Path, espera_s: f64, f: impl FnOnce() -> T) -> Result<T, String> {
    let lock = com_sufixo(path, ".lock");
    let limite = Instant::now() + Duration::from_secs_f64(espera_s);
    loop {
        match OpenOptions::new().write(true).create_new(true).open(&lock) {
            Ok(mut fd) => {
                let _ = fd.write_all(pid_proprio().to_string().as_bytes());
                break;
            }
            Err(_) => {
                if recuperar(&lock) {
                    continue;
                }
                if Instant::now() > limite {
                    return Err(format!(
                        "estado bloqueado há demasiado tempo: {}",
                        lock.display()
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let r = f();
    let _ = std::fs::remove_file(&lock);
    Ok(r)
}

/// `json.dumps(estado, ensure_ascii=False, indent=1)` byte a byte.
pub fn serializar(estado: &Value) -> String {
    // serde_json só indenta com 2 espaços por nível; as quebras dentro de strings vão escapadas, logo só há indentação real a meio
    let pretty = serde_json::to_string_pretty(estado).expect("Value serializa");
    pretty
        .split('\n')
        .map(|l| {
            let n = l.len() - l.trim_start_matches(' ').len();
            format!("{}{}", " ".repeat(n / 2), &l[n..])
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Escrita atómica: ficheiro temporário `<path>.<pid>.tmp` + rename.
pub fn guardar(path: &Path, estado: &Value) -> Result<(), String> {
    let tmp = com_sufixo(path, &format!(".{}.tmp", pid_proprio()));
    std::fs::write(&tmp, serializar(estado)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// JSON de `path`; em falta, ilegível ou inválido -> None.
pub fn ler_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

// --- lock exclusivo por SP ---

#[derive(Debug, PartialEq)]
pub enum LockErro {
    Ocupado(Value),
    Outro(String),
}

impl std::fmt::Display for LockErro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockErro::Ocupado(d) => write!(
                f,
                "SP em curso no painel {} (pid {})",
                d["painel"].as_str().unwrap_or("?"),
                d["pid"]
            ),
            LockErro::Outro(e) => write!(f, "{e}"),
        }
    }
}

impl From<String> for LockErro {
    fn from(e: String) -> Self {
        LockErro::Outro(e)
    }
}

pub(crate) fn estado_global() -> PathBuf {
    if let Some(d) = std::env::var_os("KF_STATE_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    base.join("kaizen-flow").join("estado")
}

pub fn estado_local(raiz: &Path) -> PathBuf {
    raiz.join(".kaizen").join("estado")
}

fn usa_global(raiz: &Path) -> bool {
    std::env::var_os("KF_STATE_DIR").is_some_and(|v| !v.is_empty())
        || raiz.join("kaizen.config.json").is_file()
}

pub fn estado_dir(raiz: &Path) -> PathBuf {
    if usa_global(raiz) {
        estado_global()
    } else {
        estado_local(raiz)
    }
}

pub fn estado_dirs(raiz: &Path) -> Vec<PathBuf> {
    let mut v = vec![estado_dir(raiz)];
    let l = estado_local(raiz);
    if !v.contains(&l) && l.is_dir() {
        v.push(l);
    }
    v
}

pub(crate) fn estado_ficheiro(raiz: &Path, nome: &str) -> PathBuf {
    let g = estado_dir(raiz).join(nome);
    let l = estado_local(raiz).join(nome);
    if !g.exists() && l.exists() {
        l
    } else {
        g
    }
}

fn digest(p: &Path) -> Option<Vec<u8>> {
    std::fs::read(p).ok()
}

pub struct Migracao {
    pub copiados: usize,
    pub ja_iguais: usize,
    pub conflitos: Vec<String>,
}

pub fn migrar_estado(raiz: &Path) -> Result<Migracao, String> {
    let origem = estado_local(raiz);
    let destino = estado_dir(raiz);
    let mut m = Migracao {
        copiados: 0,
        ja_iguais: 0,
        conflitos: Vec::new(),
    };
    if origem == destino || !origem.is_dir() {
        return Ok(m);
    }
    copiar_arvore(&origem, &destino, &origem, &mut m)?;
    if m.conflitos.is_empty() {
        std::fs::write(
            origem.join(".migrado"),
            destino.to_string_lossy().as_bytes(),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(m)
}

fn copiar_arvore(o: &Path, d: &Path, base: &Path, m: &mut Migracao) -> Result<(), String> {
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(o).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let alvo = d.join(e.file_name());
        if p.is_dir() {
            copiar_arvore(&p, &alvo, base, m)?;
        } else if e.file_name() == ".migrado" {
            continue;
        } else if alvo.exists() {
            if digest(&p) == digest(&alvo) {
                m.ja_iguais += 1;
            } else {
                m.conflitos
                    .push(p.strip_prefix(base).unwrap_or(&p).display().to_string());
            }
        } else {
            std::fs::copy(&p, &alvo).map_err(|e| e.to_string())?;
            if digest(&p) != digest(&alvo) {
                return Err(format!("verificação falhou: {}", p.display()));
            }
            m.copiados += 1;
        }
    }
    Ok(())
}

pub fn caminho_lock_sp(raiz: &Path, slug: &str) -> PathBuf {
    estado_ficheiro(raiz, &format!("{slug}.lock.json"))
}

pub fn escrever_lock_sp(raiz: &Path, slug: &str, dados: &Value) -> Result<(), String> {
    let p = caminho_lock_sp(raiz, slug);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    guardar(&p, dados)
}

/// `livre`, `vivo`, `orfao` (pid morto ou heartbeat antigo) ou `corrompido`; mais pid/painel/hb/ts.
pub fn dono(raiz: &Path, slug: &str, agora_t: Option<f64>) -> Value {
    let p = caminho_lock_sp(raiz, slug);
    if !p.exists() {
        return json!({"estado": "livre"});
    }
    let corrompido = json!({"estado": "corrompido"});
    let Some(Value::Object(d)) = ler_json(&p) else {
        return corrompido;
    };
    let pid = d.get("pid");
    let pid_ok = matches!(pid, None | Some(Value::Null)) || pid.is_some_and(Value::is_i64);
    let Some(hb) = d
        .get("hb")
        .filter(|v| v.is_number())
        .and_then(Value::as_f64)
    else {
        return corrompido;
    };
    if !pid_ok {
        return corrompido;
    }
    let agora_t = agora_t.unwrap_or_else(agora);
    let vivo = match pid.and_then(Value::as_i64) {
        None => agora_t - hb <= HEARTBEAT_SEM_PID_S,
        Some(n) => pid_vivo(n) && agora_t - hb <= HEARTBEAT_VELHO_S,
    };
    json!({"estado": if vivo {"vivo"} else {"orfao"}, "pid": pid.cloned().unwrap_or(Value::Null), "painel": d.get("painel").cloned().unwrap_or(Value::Null),
           "hb": d["hb"], "ts": d.get("ts").cloned().unwrap_or(Value::Null)})
}

#[derive(Debug)]
pub struct LockSp {
    pub raiz: PathBuf,
    pub slug: String,
    pub painel: String,
    pub pid: Option<i64>,
    pub ts: f64,
}

impl LockSp {
    /// Renova o lock; se já não for o dono não escreve e devolve false.
    pub fn heartbeat(&self, forcar: bool) -> Result<bool, String> {
        if !forcar {
            let atual = ler_json(&caminho_lock_sp(&self.raiz, &self.slug));
            let meu = atual.as_ref().is_some_and(|a| {
                a.get("pid").and_then(Value::as_i64) == self.pid
                    && a.get("ts").and_then(Value::as_f64) == Some(self.ts)
            });
            if !meu {
                return Ok(false);
            }
        }
        escrever_lock_sp(
            &self.raiz,
            &self.slug,
            &json!({"pid": self.pid, "painel": self.painel, "ts": self.ts, "hb": agora()}),
        )?;
        Ok(true)
    }

    pub fn dados(&self) -> Value {
        json!({"pid": self.pid, "painel": self.painel, "ts": self.ts})
    }

    /// Renova numa thread a cada `intervalo_s`; largar o `Sender` devolvido (ou `parar`) termina-a.
    #[cfg(test)]
    pub(crate) fn iniciar_heartbeat(self, intervalo_s: f64) -> Heartbeat {
        let (tx, rx) = mpsc::channel::<()>();
        let h = std::thread::spawn(move || {
            while rx.recv_timeout(Duration::from_secs_f64(intervalo_s))
                == Err(mpsc::RecvTimeoutError::Timeout)
            {
                let _ = self.heartbeat(false);
            }
        });
        Heartbeat {
            tx: Some(tx),
            h: Some(h),
        }
    }
}

#[cfg(test)]
pub(crate) struct Heartbeat {
    tx: Option<mpsc::Sender<()>>,
    h: Option<std::thread::JoinHandle<()>>,
}

#[cfg(test)]
impl Heartbeat {
    pub fn parar(&mut self) {
        self.tx.take();
        if let Some(h) = self.h.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
impl Drop for Heartbeat {
    fn drop(&mut self) {
        self.parar();
    }
}

fn civil(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `YYYYmmddTHHMMSS` (UTC) + 9 dígitos de nanossegundos.
fn carimbo() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let s = d.as_secs() as i64;
    let (a, m, dia) = civil(s.div_euclid(86_400));
    let r = s.rem_euclid(86_400);
    format!(
        "{a:04}{m:02}{dia:02}T{:02}{:02}{:02}{:09}",
        r / 3600,
        r % 3600 / 60,
        r % 60,
        d.subsec_nanos()
    )
}

fn quarentena_lock(p: &Path) -> Result<PathBuf, String> {
    let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("lock");
    let destino = p.with_file_name(format!("{nome}.corrupt-{}", carimbo()));
    std::fs::rename(p, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

pub(crate) fn painel_defeito(painel: Option<&str>) -> String {
    painel
        .map(String::from)
        .or_else(|| {
            ["HERDR_PANE_ID", "WEZTERM_PANE", "TMUX_PANE"]
                .iter()
                .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        })
        .unwrap_or_else(|| format!("pid{}", pid_proprio()))
}

/// Toma o lock do SP ou devolve `Ocupado` (dono vivo). Órfão é tomado; ilegível vai para `.corrupt-*`.
/// `pid` = pid do dono (o chamador; `None` = dono sem processo próprio).
pub fn tomar(
    raiz: &Path,
    slug: &str,
    painel: Option<&str>,
    pid: Option<i64>,
) -> Result<LockSp, LockErro> {
    let p = caminho_lock_sp(raiz, slug);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let painel = painel_defeito(painel);
    bloqueio(&p, 15.0, || {
        let d = dono(raiz, slug, None);
        match d["estado"].as_str() {
            Some("vivo") => return Err(LockErro::Ocupado(d)),
            Some("corrompido") => {
                quarentena_lock(&p)?;
            }
            _ => {}
        }
        let lk = LockSp {
            raiz: raiz.to_path_buf(),
            slug: slug.to_string(),
            painel,
            pid,
            ts: agora(),
        };
        lk.heartbeat(true)?;
        Ok(lk)
    })?
}

/// Apaga o lock se for do `pid` (e do `painel`, se dado); true se apagou. Ilegível vai para `.corrupt-*`.
pub fn libertar(
    raiz: &Path,
    slug: &str,
    pid: Option<i64>,
    painel: Option<&str>,
) -> Result<bool, String> {
    let p = caminho_lock_sp(raiz, slug);
    if !p.exists() {
        return Ok(false);
    }
    bloqueio(&p, 15.0, || {
        let atual = ler_json(&p);
        if atual.is_none() && !p.exists() {
            return Ok(false);
        }
        let Some(Value::Object(a)) =
            atual.filter(|v| v.as_object().is_some_and(|m| m.contains_key("pid")))
        else {
            quarentena_lock(&p)?;
            return Ok(false);
        };
        if a.get("pid").and_then(Value::as_i64) == pid
            && painel.is_none_or(|x| a.get("painel").and_then(Value::as_str) == Some(x))
        {
            let _ = std::fs::remove_file(&p);
            return Ok(true);
        }
        Ok(false)
    })?
}

/// Renova o heartbeat de um lock vivo (nunca ressuscita órfãos); só se o dono for `pid` ou sem processo.
pub fn renovar(raiz: &Path, slug: &str, pid: i64) -> Result<bool, String> {
    let p = caminho_lock_sp(raiz, slug);
    if !p.exists() {
        return Ok(false);
    }
    bloqueio(&p, 15.0, || {
        if dono(raiz, slug, None)["estado"] != "vivo" {
            return Ok(false);
        }
        let Some(Value::Object(mut d)) = ler_json(&p) else {
            return Ok(false);
        };
        if !matches!(d.get("pid"), None | Some(Value::Null))
            && d.get("pid").and_then(Value::as_i64) != Some(pid)
        {
            return Ok(false);
        }
        d.insert("hb".into(), json!(agora()));
        escrever_lock_sp(raiz, slug, &Value::Object(d))?;
        Ok(true)
    })?
}

// --- CLI: `kf disco ...` ---

fn opcao<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn pid_arg(args: &[String]) -> Result<Option<i64>, String> {
    match opcao(args, "--pid") {
        None => Err("falta --pid <n>|null (o pid do kf morre logo)".into()),
        Some("null") => Ok(None),
        Some(n) => n
            .parse()
            .map(Some)
            .map_err(|_| format!("--pid inválido: {n}")),
    }
}

fn ok(v: Value) -> (String, String, i32) {
    (format!("{v}\n"), String::new(), 0)
}

fn falha(msg: &str, rc: i32) -> (String, String, i32) {
    (
        format!("{}\n", json!({"v": VERSAO, "erro": msg})),
        format!("{msg}\n"),
        rc,
    )
}

pub fn run(args: &[String], stdin: &[u8]) -> (String, String, i32) {
    const USO: &str =
        "uso: kf disco <dono|ler-json|guardar|lock tomar|libertar|renovar> ... --json";
    let Some(cmd) = args.first().map(String::as_str) else {
        return falha(USO, 2);
    };
    let (sub, resto) = if cmd == "lock" {
        (
            args.get(1).map(String::as_str).unwrap_or(""),
            &args[args.len().min(2)..],
        )
    } else {
        ("", &args[1..])
    };
    let raiz = opcao(resto, "--raiz").map(Path::new);
    let slug = opcao(resto, "--slug");
    let com_sp = || {
        raiz.zip(slug)
            .ok_or_else(|| "faltam --raiz e --slug".to_string())
    };
    let r: Result<Value, (String, i32)> = (|| match (cmd, sub) {
        ("dono", _) => {
            let (r, s) = com_sp().map_err(|e| (e, 2))?;
            let t = opcao(resto, "--agora").and_then(|t| t.parse().ok());
            Ok(json!({"v": VERSAO, "dono": dono(r, s, t)}))
        }
        ("ler-json", _) => {
            let p = opcao(resto, "--path").ok_or(("falta --path".to_string(), 2))?;
            Ok(json!({"v": VERSAO, "valor": ler_json(Path::new(p))}))
        }
        ("guardar", _) => {
            let p = opcao(resto, "--path").ok_or(("falta --path".to_string(), 2))?;
            let v: Value =
                serde_json::from_slice(stdin).map_err(|e| (format!("stdin não é JSON: {e}"), 2))?;
            guardar(Path::new(p), &v).map_err(|e| (e, 2))?;
            Ok(json!({"v": VERSAO, "guardado": true}))
        }
        ("lock", "tomar") => {
            let (r, s) = com_sp().map_err(|e| (e, 2))?;
            let pid = pid_arg(resto).map_err(|e| (e, 2))?;
            match tomar(r, s, opcao(resto, "--painel"), pid) {
                Ok(lk) => Ok(json!({"v": VERSAO, "lock": lk.dados()})),
                Err(LockErro::Ocupado(d)) => Err((
                    json!({"v": VERSAO, "erro": "LockOcupado", "dono": d}).to_string(),
                    3,
                )),
                Err(LockErro::Outro(e)) => Err((e, 2)),
            }
        }
        ("lock", "libertar") => {
            let (r, s) = com_sp().map_err(|e| (e, 2))?;
            let pid = pid_arg(resto).map_err(|e| (e, 2))?;
            Ok(
                json!({"v": VERSAO, "libertado": libertar(r, s, pid, opcao(resto, "--painel")).map_err(|e| (e, 2))?}),
            )
        }
        ("lock", "renovar") => {
            let (r, s) = com_sp().map_err(|e| (e, 2))?;
            let pid = pid_arg(resto)
                .map_err(|e| (e, 2))?
                .ok_or(("renovar exige --pid numérico".to_string(), 2))?;
            Ok(json!({"v": VERSAO, "renovado": renovar(r, s, pid).map_err(|e| (e, 2))?}))
        }
        _ => Err((USO.to_string(), 2)),
    })();
    match r {
        Ok(v) => ok(v),
        Err((m, 3)) => (format!("{m}\n"), "LockOcupado\n".into(), 3),
        Err((m, rc)) => falha(&m, rc),
    }
}

#[cfg(test)]
mod estado_tests {
    use super::tests::ENV;
    use super::*;

    #[test]
    fn plain_root_stays_local_and_client_root_goes_global() {
        let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var_os("KF_STATE_DIR");
        std::env::remove_var("KF_STATE_DIR");
        let t = std::env::temp_dir().join(format!("kfd-{}", std::process::id()));
        let r = t.join("r");
        std::fs::create_dir_all(&r).unwrap();
        assert_eq!(estado_dir(&r), r.join(".kaizen/estado"));
        std::fs::write(r.join("kaizen.config.json"), "{}").unwrap();
        assert_eq!(estado_dir(&r), estado_global());
        std::fs::remove_dir_all(&t).unwrap();
        if let Some(v) = saved {
            std::env::set_var("KF_STATE_DIR", v);
        }
    }

    #[test]
    fn migration_copies_verifies_is_idempotent_and_flags_conflicts() {
        let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let t = std::env::temp_dir().join(format!("kfm-{}", std::process::id()));
        let r = t.join("r");
        let loc = r.join(".kaizen/estado");
        std::fs::create_dir_all(loc.join("arquivo")).unwrap();
        std::fs::write(loc.join("a.json"), "1").unwrap();
        std::fs::write(loc.join("arquivo/b.json"), "2").unwrap();
        std::fs::write(r.join("kaizen.config.json"), "{}").unwrap();
        let g = t.join("g");
        std::env::set_var("KF_STATE_DIR", &g);
        let m = migrar_estado(&r).unwrap();
        assert_eq!((m.copiados, m.ja_iguais, m.conflitos.len()), (2, 0, 0));
        assert_eq!(
            std::fs::read_to_string(g.join("arquivo/b.json")).unwrap(),
            "2"
        );
        assert!(loc.join(".migrado").is_file());
        let m = migrar_estado(&r).unwrap();
        assert_eq!((m.copiados, m.ja_iguais), (0, 2));
        std::fs::write(loc.join("a.json"), "changed").unwrap();
        assert_eq!(migrar_estado(&r).unwrap().conflitos, vec!["a.json"]);
        assert_eq!(estado_ficheiro(&r, "a.json"), g.join("a.json"));
        std::fs::remove_file(g.join("a.json")).unwrap();
        assert_eq!(estado_ficheiro(&r, "a.json"), loc.join("a.json"));
        std::env::remove_var("KF_STATE_DIR");
        std::fs::remove_dir_all(&t).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/bibliotecas/disco")
    }

    pub(super) static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    thread_local! {
        static GUARD: std::cell::RefCell<Option<std::sync::MutexGuard<'static, ()>>> =
            const { std::cell::RefCell::new(None) };
    }

    fn tmp(nome: &str) -> PathBuf {
        GUARD.with(|g| {
            if g.borrow().is_none() {
                *g.borrow_mut() = Some(ENV.lock().unwrap_or_else(|e| e.into_inner()));
            }
        });
        let d = std::env::temp_dir().join(format!("kf-disco-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn dono_igual_ao_esperado() {
        let mut vistas = 0;
        for e in std::fs::read_dir(fixtures()).unwrap() {
            let dir = e.unwrap().path();
            let esperado: Value =
                serde_json::from_slice(&std::fs::read(dir.join("esperado.json")).unwrap()).unwrap();
            assert_eq!(
                json!({"v": 1, "dono": dono(&dir, "sp", Some(1050.0))}),
                esperado,
                "caso {}",
                dir.display()
            );
            vistas += 1;
        }
        assert_eq!(vistas, 5);
    }

    #[test]
    fn pid_vivo_proprio_e_morto() {
        assert!(pid_vivo(pid_proprio()));
        assert!(!pid_vivo(PID_MAX));
        assert!(!pid_vivo(0));
        assert!(!pid_vivo(-5));
        assert!(!pid_vivo(PID_MAX + 1));
    }

    #[test]
    fn guardar_usa_indent_1_sem_escapar_unicode_e_nao_deixa_tmp() {
        let d = tmp("guardar");
        let p = d.join("a.json");
        guardar(&p, &json!({"a": [1, 2], "b": {"c": "é"}, "v": []})).unwrap();
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "{\n \"a\": [\n  1,\n  2\n ],\n \"b\": {\n  \"c\": \"é\"\n },\n \"v\": []\n}"
        );
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }

    #[test]
    fn falha_na_escrita_nao_deixa_estado_parcial_e_retry_limpo() {
        let d = tmp("falha-escrita");
        let p = d.join("a.json");
        guardar(&p, &json!({"v": 1})).unwrap();
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        assert!(guardar(&p, &json!({"v": 2})).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir(&p).unwrap();
        guardar(&p, &json!({"v": 3})).unwrap();
        assert_eq!(ler_json(&p).unwrap()["v"], json!(3));
    }

    #[test]
    fn ler_json_tolerante() {
        let d = tmp("ler");
        assert_eq!(ler_json(&d.join("nada.json")), None);
        std::fs::write(d.join("m.json"), "{").unwrap();
        assert_eq!(ler_json(&d.join("m.json")), None);
    }

    #[test]
    fn bloqueio_exclui_e_recupera_dono_morto() {
        let d = tmp("bloq");
        let p = d.join("x.json");
        bloqueio(&p, 1.0, || assert!(com_sufixo(&p, ".lock").exists())).unwrap();
        assert!(!com_sufixo(&p, ".lock").exists());
        std::fs::write(com_sufixo(&p, ".lock"), PID_MAX.to_string()).unwrap(); // pid morto
        assert_eq!(bloqueio(&p, 1.0, || 7), Ok(7));
        std::fs::write(com_sufixo(&p, ".lock"), pid_proprio().to_string()).unwrap(); // dono vivo
        assert!(bloqueio(&p, 0.1, || ())
            .unwrap_err()
            .starts_with("estado bloqueado há demasiado tempo"));
    }

    #[test]
    fn tomar_ocupado_orfao_e_corrompido() {
        let d = tmp("tomar");
        let lk = tomar(&d, "s", Some("p1"), Some(pid_proprio())).unwrap();
        match tomar(&d, "s", Some("p2"), Some(pid_proprio())) {
            Err(LockErro::Ocupado(x)) => assert_eq!(x["painel"], "p1"),
            o => panic!("esperava Ocupado, veio {o:?}"),
        }
        assert!(!libertar(&d, "s", Some(1), None).unwrap()); // pid alheio
        assert!(!libertar(&d, "s", lk.pid, Some("outro")).unwrap()); // painel alheio
        assert!(libertar(&d, "s", lk.pid, None).unwrap());
        // órfão (pid morto) é tomado
        escrever_lock_sp(
            &d,
            "s",
            &json!({"pid": PID_MAX, "painel": "x", "ts": 1.0, "hb": agora()}),
        )
        .unwrap();
        assert_eq!(dono(&d, "s", None)["estado"], "orfao");
        tomar(&d, "s", Some("p3"), None).unwrap();
        // corrompido vai para .corrupt-*
        std::fs::write(caminho_lock_sp(&d, "s"), "lixo").unwrap();
        tomar(&d, "s", Some("p4"), None).unwrap();
        let n = std::fs::read_dir(d.join(".kaizen/estado"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(".corrupt-")
            })
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn libertar_sem_chave_pid_poe_em_quarentena() {
        let d = tmp("quar");
        escrever_lock_sp(&d, "s", &json!({"painel": "x", "hb": 1.0})).unwrap();
        assert!(!libertar(&d, "s", Some(1), None).unwrap());
        assert!(!caminho_lock_sp(&d, "s").exists());
    }

    #[test]
    fn renovar_so_vivo_e_do_pid() {
        let d = tmp("renovar");
        assert!(!renovar(&d, "s", 1).unwrap()); // sem lock
        let lk = tomar(&d, "s", Some("p"), Some(pid_proprio())).unwrap();
        let antes = ler_json(&caminho_lock_sp(&d, "s")).unwrap()["hb"]
            .as_f64()
            .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert!(!renovar(&d, "s", 1).unwrap()); // pid alheio
        assert!(renovar(&d, "s", pid_proprio()).unwrap());
        assert!(
            ler_json(&caminho_lock_sp(&d, "s")).unwrap()["hb"]
                .as_f64()
                .unwrap()
                > antes
        );
        drop(lk);
        escrever_lock_sp(
            &d,
            "s",
            &json!({"pid": PID_MAX, "painel": "x", "ts": 1.0, "hb": agora()}),
        )
        .unwrap();
        assert!(!renovar(&d, "s", PID_MAX).unwrap()); // órfão não ressuscita
    }

    #[test]
    fn heartbeat_so_do_dono_e_thread_para() {
        let d = tmp("hb");
        let lk = tomar(&d, "s", Some("p"), Some(pid_proprio())).unwrap();
        assert!(lk.heartbeat(false).unwrap());
        let alheio = LockSp {
            raiz: d.clone(),
            slug: "s".into(),
            painel: "q".into(),
            pid: Some(pid_proprio()),
            ts: lk.ts + 1.0,
        };
        assert!(!alheio.heartbeat(false).unwrap());
        let antes = ler_json(&caminho_lock_sp(&d, "s")).unwrap()["hb"]
            .as_f64()
            .unwrap();
        let mut h = lk.iniciar_heartbeat(0.02);
        std::thread::sleep(Duration::from_millis(120));
        h.parar();
        assert!(
            ler_json(&caminho_lock_sp(&d, "s")).unwrap()["hb"]
                .as_f64()
                .unwrap()
                > antes
        );
    }

    #[test]
    fn carimbo_tem_formato() {
        let c = carimbo();
        assert_eq!(c.len(), 15 + 9);
        assert_eq!(&c[8..9], "T");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
    }

    #[test]
    fn run_tomar_ocupado_rc3() {
        let d = tmp("run");
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let base = [
            "lock",
            "tomar",
            "--raiz",
            d.to_str().unwrap(),
            "--slug",
            "s",
            "--pid",
            &pid_proprio().to_string(),
            "--painel",
            "p",
        ];
        assert_eq!(run(&a(&base), b"").2, 0);
        let (o, _, rc) = run(&a(&base), b"");
        assert_eq!(rc, 3);
        assert_eq!(
            serde_json::from_str::<Value>(&o).unwrap()["erro"],
            "LockOcupado"
        );
        assert_eq!(
            run(
                &a(&[
                    "lock",
                    "tomar",
                    "--raiz",
                    d.to_str().unwrap(),
                    "--slug",
                    "s"
                ]),
                b""
            )
            .2,
            2
        ); // sem --pid
    }
}
