use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::loops;

const DEFAULT_TIMEOUT_S: u64 = 60;
const POLL: Duration = Duration::from_millis(200);
const ASK_USAGE: &str = "uso: kf perguntar --pergunta T --opcao A --opcao B [--recomendada A] [--default A --timeout S] [--multipla] [--auto] [--esperar]";
const ANSWER_USAGE: &str = "uso: kf resposta <valor> [--id ID] | --ler [--id ID] | --listar";

#[derive(Default)]
struct Request {
    question: String,
    options: Vec<String>,
    recommended: Option<String>,
    default: Option<String>,
    timeout: Option<u64>,
    multiple: bool,
    auto: bool,
    wait: bool,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn store_dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(dir) = var("KF_QUESTION_DIR") {
        return PathBuf::from(dir);
    }
    var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(var("HOME").unwrap_or_default()).join(".local/state"))
        .join("kaizen-flow/questions")
}

fn parse_request(args: &[String]) -> Result<Request, String> {
    let mut request = Request::default();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--multipla" => request.multiple = true,
            "--auto" => request.auto = true,
            "--esperar" => request.wait = true,
            "--pergunta" | "--opcao" | "--recomendada" | "--default" | "--timeout" => {
                let value = rest.next().ok_or(format!("{flag} sem valor"))?.clone();
                match flag.as_str() {
                    "--pergunta" => request.question = value,
                    "--opcao" => request.options.push(value),
                    "--recomendada" => request.recommended = Some(value),
                    "--default" => request.default = Some(value),
                    _ => {
                        request.timeout = Some(
                            value
                                .parse()
                                .map_err(|_| format!("--timeout inválido: {value}"))?,
                        )
                    }
                }
            }
            other => return Err(format!("argumento desconhecido: {other}")),
        }
    }
    validate(&request)?;
    Ok(request)
}

fn validate(request: &Request) -> Result<(), String> {
    if request.question.trim().is_empty() || request.options.len() < 2 {
        return Err("é preciso --pergunta e pelo menos duas --opcao".into());
    }
    for chosen in [&request.recommended, &request.default]
        .into_iter()
        .flatten()
    {
        if !request.options.contains(chosen) {
            return Err(format!("\"{chosen}\" não é uma das opções"));
        }
    }
    if request.timeout.is_some() && (request.default.is_none() || request.multiple) {
        return Err("--timeout exige --default e não se aplica a --multipla".into());
    }
    Ok(())
}

fn ordered_options(request: &Request) -> Vec<String> {
    let mut options = request.options.clone();
    if let Some(at) = request
        .recommended
        .as_ref()
        .and_then(|r| options.iter().position(|o| o == r))
    {
        let first = options.remove(at);
        options.insert(0, first);
    }
    options
}

fn deadline_seconds(request: &Request) -> Option<u64> {
    request.default.as_ref()?;
    if request.multiple {
        return None;
    }
    let env = std::env::var("ASK_TIMEOUT_S")
        .ok()
        .and_then(|v| v.parse::<u64>().ok());
    if env == Some(0) {
        return None;
    }
    Some(request.timeout.or(env).unwrap_or(DEFAULT_TIMEOUT_S))
}

fn inside_loop() -> bool {
    !loops::ativos(None, loops::session_id().as_deref()).is_empty()
}

fn path_of(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn load(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn save(dir: &Path, record: &Value) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let id = record["id"].as_str().unwrap_or_default();
    let temp = dir.join(format!("{id}.{}.tmp", std::process::id()));
    std::fs::write(&temp, record.to_string())?;
    std::fs::rename(temp, path_of(dir, id))
}

fn records(dir: &Path) -> Vec<Value> {
    let mut found: Vec<Value> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| load(&p))
        .collect();
    found.sort_by_key(|r| r["created_ms"].as_u64());
    found
}

fn answered(record: &Value) -> bool {
    record["answer"].is_string()
}

fn record_answer(record: &mut Value, answer: &str, source: &str) {
    record["answer"] = json!(answer);
    record["source"] = json!(source);
}

fn expire(dir: &Path, record: &mut Value) -> std::io::Result<()> {
    let expired = record["deadline_ms"]
        .as_u64()
        .is_some_and(|d| now_ms() >= d);
    if expired && !answered(record) {
        let default = record["default"].as_str().unwrap_or_default().to_string();
        record_answer(record, &default, "timeout");
        save(dir, record)?;
    }
    Ok(())
}

fn answer_line(record: &Value) -> String {
    format!(
        "resposta: {} (origem: {})",
        record["answer"].as_str().unwrap_or_default(),
        record["source"].as_str().unwrap_or_default()
    )
}

fn print_block(id: &str, request: &Request, options: &[String], deadline: Option<u64>) {
    println!("DECISÃO PENDENTE");
    println!("id: {id}");
    println!("{}", request.question);
    for (index, option) in options.iter().enumerate() {
        let mark = if request.recommended.as_ref() == Some(option) {
            " (recomendada)"
        } else {
            ""
        };
        println!("  {}) {option}{mark}", index + 1);
    }
    println!("  ou texto livre");
    if request.multiple {
        println!("escolha múltipla: separa os números com vírgulas");
    }
    if let (Some(seconds), Some(default)) = (deadline, &request.default) {
        println!("sem resposta em {seconds} s: {default}");
    }
    println!("responder: kf resposta <número|texto> --id {id}");
    let _ = std::io::stdout().flush();
}

fn ask(args: &[String]) -> Result<u8, (u8, String)> {
    let request = parse_request(args).map_err(|e| (2, format!("{e}\n{ASK_USAGE}")))?;
    let io = |e: std::io::Error| (1, format!("estado da pergunta: {e}"));
    let dir = store_dir();
    let created = now_ms();
    let id = format!("q{created}-{}", std::process::id());
    let options = ordered_options(&request);
    let unattended = if inside_loop() {
        Some("loop")
    } else if request.auto {
        Some("auto")
    } else {
        None
    };
    let deadline = deadline_seconds(&request).filter(|_| unattended.is_none());
    let mut record = json!({
        "id": id,
        "created_ms": created,
        "question": request.question,
        "options": options,
        "multiple": request.multiple,
        "default": request.default,
        "deadline_ms": deadline.map(|s| created + s * 1000),
    });
    if let Some(source) = unattended {
        let Some(chosen) = request.default.as_ref().or(request.recommended.as_ref()) else {
            return Err((
                3,
                format!("modo {source} sem --default nem --recomendada: bloqueado"),
            ));
        };
        record_answer(&mut record, chosen, source);
        save(&dir, &record).map_err(io)?;
        println!("{}", request.question);
        println!("{}", answer_line(&record));
        return Ok(0);
    }
    save(&dir, &record).map_err(io)?;
    print_block(&id, &request, &options, deadline);
    if !request.wait {
        return Ok(0);
    }
    loop {
        let mut current =
            load(&path_of(&dir, &id)).ok_or((1, "a pergunta desapareceu".to_string()))?;
        expire(&dir, &mut current).map_err(io)?;
        if answered(&current) {
            println!("{}", answer_line(&current));
            return Ok(0);
        }
        std::thread::sleep(POLL);
    }
}

fn resolve_value(record: &Value, value: &str) -> String {
    let options: Vec<&str> = record["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let pick = |part: &str| {
        part.trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| options.get(n).copied())
    };
    if record["multiple"] == json!(true) {
        let picked: Option<Vec<&str>> = value.split(',').map(pick).collect();
        if let Some(picked) = picked {
            return picked.join(", ");
        }
    }
    pick(value).map_or_else(|| value.to_string(), str::to_string)
}

fn select(dir: &Path, id: Option<&str>, include_answered: bool) -> Result<Value, (u8, String)> {
    let all = records(dir);
    if let Some(id) = id {
        return all
            .into_iter()
            .find(|r| r["id"] == json!(id))
            .ok_or((2, format!("pergunta desconhecida: {id}")));
    }
    let pending: Vec<&Value> = all.iter().filter(|r| !answered(r)).collect();
    match pending.as_slice() {
        [only] => Ok((*only).clone()),
        [] => all
            .last()
            .filter(|_| include_answered)
            .cloned()
            .ok_or((2, "não há perguntas pendentes".to_string())),
        several => {
            let ids: Vec<&str> = several.iter().filter_map(|r| r["id"].as_str()).collect();
            Err((
                2,
                format!("várias perguntas pendentes, usa --id: {}", ids.join(", ")),
            ))
        }
    }
}

fn answer(args: &[String]) -> Result<u8, (u8, String)> {
    let usage = || (2, ANSWER_USAGE.to_string());
    let (mut id, mut value, mut read, mut list) = (None, None, false, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--id" => id = Some(rest.next().ok_or_else(usage)?.as_str()),
            "--ler" => read = true,
            "--listar" => list = true,
            other if value.is_none() && !other.starts_with("--") => value = Some(other),
            _ => return Err(usage()),
        }
    }
    let io = |e: std::io::Error| (1, format!("estado da pergunta: {e}"));
    let dir = store_dir();
    if list {
        for mut record in records(&dir) {
            expire(&dir, &mut record).map_err(io)?;
            if !answered(&record) {
                println!(
                    "{}  {}",
                    record["id"].as_str().unwrap_or_default(),
                    record["question"].as_str().unwrap_or_default()
                );
            }
        }
        return Ok(0);
    }
    if !read && value.is_none() {
        return Err(usage());
    }
    let mut record = select(&dir, id, read)?;
    expire(&dir, &mut record).map_err(io)?;
    if read {
        if answered(&record) {
            println!("{}", answer_line(&record));
            return Ok(0);
        }
        println!("pendente: {}", record["id"].as_str().unwrap_or_default());
        return Ok(1);
    }
    let chosen = resolve_value(&record, value.unwrap_or_default());
    record_answer(&mut record, &chosen, "utilizador");
    save(&dir, &record).map_err(io)?;
    println!("{}", answer_line(&record));
    Ok(0)
}

fn report(result: Result<u8, (u8, String)>) -> u8 {
    result.unwrap_or_else(|(code, message)| {
        eprintln!("{message}");
        code
    })
}

pub fn run_ask(args: &[String]) -> u8 {
    report(ask(args))
}

pub fn run_answer(args: &[String]) -> u8 {
    report(answer(args))
}
