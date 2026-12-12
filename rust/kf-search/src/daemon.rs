use crate::bench::load_docs;
use crate::corpus::list_files;
use crate::embed::{cache_root, Bge, Embed};
use crate::lexical::stems;
use crate::lexindex::{load_or_build, LexIndex};
use crate::search::{
    answer, distinct_docs, fingerprint, format_paths, fresh_vectors, lexical_path, sync_vectors,
    FUSION_DEPTH,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAGIC: &str = "KFS1";
const DEFAULT_IDLE_SECS: u64 = 900;
const CLIENT_TIMEOUT_SECS: u64 = 60;
const INDEX_TIMEOUT_SECS: u64 = 14400;

pub(crate) fn socket_path() -> PathBuf {
    cache_root().join("serve.sock")
}

fn disabled() -> bool {
    std::env::var("KF_SEARCH_DAEMON").is_ok_and(|v| v == "off")
}

type VectorSet = Vec<(String, Vec<f32>)>;
type VectorCache = HashMap<(PathBuf, usize), (String, VectorSet)>;

pub(crate) struct State {
    embedder: Box<dyn Embed>,
    vectors: VectorCache,
    lex: HashMap<PathBuf, LexIndex>,
}

impl State {
    pub(crate) fn new(embedder: Box<dyn Embed>) -> State {
        State {
            embedder,
            vectors: HashMap::new(),
            lex: HashMap::new(),
        }
    }
}

fn handle_index(request: &str, state: &mut State) -> String {
    let mut lines = request.lines().skip(2);
    let root = match lines.next() {
        Some(r) if !r.is_empty() => PathBuf::from(r),
        _ => return "ERR bad request\n".to_string(),
    };
    let Some(chunks) = lines.next().and_then(|v| v.parse::<usize>().ok()) else {
        return "ERR bad request\n".to_string();
    };
    if !root.is_dir() {
        return "ERR bad request\n".to_string();
    }
    let files = list_files(&root);
    let stamp = fingerprint(&files, chunks);
    let key = (root.clone(), chunks);
    if let Some(v) = fresh_vectors(&root, &stamp, chunks, &state.embedder.id()) {
        let reply = format!("OK\ndocs {} · chunks {}\n", distinct_docs(&v), v.len());
        state.vectors.insert(key, (stamp, v));
        return reply;
    }
    let docs = load_docs(&root, Path::new(""));
    match sync_vectors(&root, &docs, chunks, state.embedder.as_mut(), Some(&stamp)) {
        Ok(v) => {
            let reply = format!("OK\ndocs {} · chunks {}\n", docs.len(), v.len());
            state.vectors.insert(key, (stamp, v));
            reply
        }
        Err(e) => format!("ERR {}\n", e.replace('\n', " ")),
    }
}

pub(crate) fn handle(request: &str, state: &mut State) -> String {
    let mut lines = request.lines();
    if lines.next() != Some(MAGIC) {
        return "ERR bad request\n".to_string();
    }
    if request.lines().nth(1) == Some("INDEX") {
        return handle_index(request, state);
    }
    let root = match lines.next() {
        Some(r) if !r.is_empty() => PathBuf::from(r),
        _ => return "ERR bad request\n".to_string(),
    };
    let chunks = lines.next().and_then(|v| v.parse::<usize>().ok());
    let k = lines.next().and_then(|v| v.parse::<usize>().ok());
    let query = lines.next().unwrap_or("").to_string();
    let (Some(chunks), Some(k)) = (chunks, k) else {
        return "ERR bad request\n".to_string();
    };
    if query.trim().is_empty() || !root.is_dir() {
        return "ERR bad request\n".to_string();
    }
    let files = list_files(&root);
    let stamp = fingerprint(&files, chunks);
    let key = (root.clone(), chunks);
    let cached = state.vectors.get(&key).is_some_and(|(s, _)| s == &stamp);
    if !cached {
        state.vectors.remove(&key);
        match fresh_vectors(&root, &stamp, chunks, &state.embedder.id()) {
            Some(v) => {
                state.vectors.insert(key.clone(), (stamp, v));
            }
            None => return "STALE\n".to_string(),
        }
    }
    let lex_fresh = state.lex.get(&root).is_some_and(|l| l.matches(&files));
    if !lex_fresh {
        match load_or_build(&root, &lexical_path(&root)) {
            Ok(l) => {
                state.lex.insert(root.clone(), l);
            }
            Err(e) => return format!("ERR {e}\n"),
        }
    }
    let lex = state.lex[&root].rank_bm25(&stems(&query), FUSION_DEPTH);
    let vectors = &state.vectors[&key].1;
    match answer(&query, k, lex, state.embedder.as_mut(), vectors) {
        Ok(paths) => format!("OK\n{}", format_paths(&paths)),
        Err(e) => format!("ERR {e}\n"),
    }
}

#[cfg(unix)]
mod net {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    fn exchange(sock: &Path, request: &str) -> Option<String> {
        exchange_for(sock, request, CLIENT_TIMEOUT_SECS)
    }

    fn exchange_for(sock: &Path, request: &str, secs: u64) -> Option<String> {
        let mut stream = UnixStream::connect(sock).ok()?;
        let timeout = Some(Duration::from_secs(secs));
        stream.set_read_timeout(timeout).ok()?;
        stream.set_write_timeout(timeout).ok()?;
        stream.write_all(request.as_bytes()).ok()?;
        stream.shutdown(std::net::Shutdown::Write).ok()?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply).ok()?;
        Some(reply)
    }

    pub(crate) fn ask(root: &Path, chunks: usize, k: usize, query: &str) -> Option<String> {
        if disabled() {
            return None;
        }
        let root = root.to_str()?;
        if root.contains('\n') {
            return None;
        }
        let query = query.replace(['\n', '\r'], " ");
        let request = format!("{MAGIC}\n{root}\n{chunks}\n{k}\n{query}\n");
        let reply = exchange(&socket_path(), &request)?;
        reply.strip_prefix("OK\n").map(str::to_string)
    }

    pub(crate) fn index(root: &Path, chunks: usize) -> Option<String> {
        if disabled() {
            return None;
        }
        let root = root.to_str()?;
        if root.contains('\n') {
            return None;
        }
        let request = format!("{MAGIC}\nINDEX\n{root}\n{chunks}\n");
        let reply = exchange_for(&socket_path(), &request, INDEX_TIMEOUT_SECS)?;
        reply.strip_prefix("OK\n").map(str::to_string)
    }

    pub(crate) fn ensure_running() {
        if disabled() {
            return;
        }
        let sock = socket_path();
        if UnixStream::connect(&sock).is_ok() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let _ = Command::new(exe)
            .arg("serve")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
    }

    pub(crate) fn stop() -> bool {
        exchange(&socket_path(), &format!("{MAGIC}\nSTOP\n")).is_some()
    }

    fn bind(sock: &Path) -> Result<UnixListener, String> {
        if let Some(parent) = sock.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("serve: {e}"))?;
        }
        match UnixListener::bind(sock) {
            Ok(l) => Ok(l),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if UnixStream::connect(sock).is_ok() {
                    return Err("serve: already running".to_string());
                }
                std::fs::remove_file(sock).map_err(|e| format!("serve: {e}"))?;
                UnixListener::bind(sock).map_err(|e| format!("serve: {e}"))
            }
            Err(e) => Err(format!("serve: {e}")),
        }
    }

    pub(crate) fn serve(sock: &Path, idle: Duration, state: &mut State) -> Result<(), String> {
        let listener = bind(sock)?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("serve: {e}"))?;
        let mut last = Instant::now();
        let outcome = loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    last = Instant::now();
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let mut request = String::new();
                    if stream.read_to_string(&mut request).is_err() {
                        continue;
                    }
                    if request.starts_with(&format!("{MAGIC}\nSTOP\n")) {
                        let _ = stream.write_all(b"OK\n");
                        break Ok(());
                    }
                    let reply = handle(&request, state);
                    let _ = stream.write_all(reply.as_bytes());
                    last = Instant::now();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if last.elapsed() >= idle {
                        break Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => break Err(format!("serve: {e}")),
            }
        };
        let _ = std::fs::remove_file(sock);
        outcome
    }
}

#[cfg(not(unix))]
mod net {
    use super::*;

    pub(crate) fn ask(_: &Path, _: usize, _: usize, _: &str) -> Option<String> {
        None
    }

    pub(crate) fn index(_: &Path, _: usize) -> Option<String> {
        None
    }

    pub(crate) fn ensure_running() {}

    pub(crate) fn stop() -> bool {
        false
    }

    pub(crate) fn serve(_: &Path, _: std::time::Duration, _: &mut State) -> Result<(), String> {
        Err("serve: unsupported on this platform".to_string())
    }
}

pub(crate) use net::{ask, ensure_running, index as index_remote};

pub(crate) fn run_serve(args: &[String]) -> (String, String, i32) {
    let mut idle = DEFAULT_IDLE_SECS;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--idle" => match args.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                Some(v) if v > 0 => {
                    idle = v;
                    i += 2;
                }
                _ => {
                    return (
                        String::new(),
                        "kf search: --idle needs a positive number of seconds\n".to_string(),
                        2,
                    )
                }
            },
            other => {
                return (
                    String::new(),
                    format!("kf search: unknown serve argument {other}\n"),
                    2,
                )
            }
        }
    }
    let embedder = match Bge::load() {
        Ok(e) => e,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
    };
    let mut state = State::new(Box::new(embedder));
    match net::serve(
        &socket_path(),
        std::time::Duration::from_secs(idle),
        &mut state,
    ) {
        Ok(()) => (String::new(), String::new(), 0),
        Err(e) => (String::new(), format!("kf search: {e}\n"), 1),
    }
}

pub(crate) fn run_stop() -> (String, String, i32) {
    if net::stop() {
        ("kf search: server stopped\n".to_string(), String::new(), 0)
    } else {
        (
            String::new(),
            "kf search: no server running\n".to_string(),
            1,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::normalize;
    use crate::lexical::Doc;
    use crate::search::{index_path, sync_vectors};

    struct Fake;

    impl Embed for Fake {
        fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
            Ok(texts
                .iter()
                .map(|t| normalize(vec![t.len() as f32, 1.0, 0.0]))
                .collect())
        }
        fn id(&self) -> String {
            "fake".to_string()
        }
    }

    fn corpus(dir: &Path) {
        std::fs::write(dir.join("a.md"), "merge worktree branch\n").unwrap();
        std::fs::write(dir.join("b.md"), "recipe for dinner tonight\n").unwrap();
    }

    fn index(dir: &Path, cache: &Path) -> String {
        std::env::set_var("KF_SEARCH_CACHE", cache);
        let files = list_files(dir);
        let stamp = fingerprint(&files, 4);
        let docs: Vec<Doc> = files
            .iter()
            .map(|f| Doc::new(&f.rel, &std::fs::read_to_string(&f.abs).unwrap()))
            .collect();
        sync_vectors(dir, &docs, 4, &mut Fake, Some(&stamp)).unwrap();
        assert!(index_path(dir).is_file());
        stamp
    }

    fn request(root: &Path, query: &str) -> String {
        format!("{MAGIC}\n{}\n4\n5\n{query}\n", root.display())
    }

    #[test]
    fn answers_fresh_and_reports_stale_after_a_change() {
        let _guard = crate::embed::TEST_ENV
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        corpus(work.path());
        index(work.path(), cache.path());
        let mut state = State::new(Box::new(Fake));
        let reply = handle(&request(work.path(), "merge"), &mut state);
        assert!(reply.starts_with("OK\n1. a.md"), "{reply}");
        std::fs::write(work.path().join("a.md"), "changed content here\n").unwrap();
        assert_eq!(
            handle(&request(work.path(), "merge"), &mut state),
            "STALE\n"
        );
    }

    #[test]
    fn index_request_builds_then_reports_unchanged_and_serves_queries() {
        let _guard = crate::embed::TEST_ENV
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        std::env::set_var("KF_SEARCH_CACHE", cache.path());
        corpus(work.path());
        let mut state = State::new(Box::new(Fake));
        let req = format!("{MAGIC}\nINDEX\n{}\n4\n", work.path().display());
        assert_eq!(handle(&req, &mut state), "OK\ndocs 2 · chunks 2\n");
        assert_eq!(handle(&req, &mut state), "OK\ndocs 2 · chunks 2\n");
        let reply = handle(&request(work.path(), "merge"), &mut state);
        assert!(reply.starts_with("OK\n1. a.md"), "{reply}");
        std::fs::write(work.path().join("a.md"), "changed content here\n").unwrap();
        assert_eq!(handle(&req, &mut state), "OK\ndocs 2 · chunks 2\n");
        let reply = handle(&request(work.path(), "changed"), &mut state);
        assert!(reply.starts_with("OK\n1. a.md"), "{reply}");
    }

    #[test]
    fn index_request_rejects_bad_input() {
        let mut state = State::new(Box::new(Fake));
        let magic = MAGIC;
        assert!(handle(&format!("{magic}\nINDEX\n\n4\n"), &mut state).starts_with("ERR"));
        assert!(handle(
            &format!("{magic}\nINDEX\n/nonexistent-dir-x\n4\n"),
            &mut state
        )
        .starts_with("ERR"));
        assert!(handle(&format!("{magic}\nINDEX\n/tmp\nx\n"), &mut state).starts_with("ERR"));
    }

    #[test]
    fn rejects_malformed_requests() {
        let mut state = State::new(Box::new(Fake));
        assert!(handle("nope", &mut state).starts_with("ERR"));
        assert!(
            handle(&format!("{MAGIC}\n/nonexistent-dir\n4\n5\nq\n"), &mut state).starts_with("ERR")
        );
        assert!(handle(&format!("{MAGIC}\n/tmp\nx\n5\nq\n"), &mut state).starts_with("ERR"));
        assert!(handle(&format!("{MAGIC}\n/tmp\n4\n5\n  \n"), &mut state).starts_with("ERR"));
    }

    #[cfg(unix)]
    #[test]
    fn serves_over_the_socket_and_stops_on_idle() {
        let _guard = crate::embed::TEST_ENV
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        corpus(work.path());
        index(work.path(), cache.path());
        let sock = cache.path().join("t.sock");
        let sock2 = sock.clone();
        let server = std::thread::spawn(move || {
            let mut state = State::new(Box::new(Fake));
            net::serve(&sock2, std::time::Duration::from_millis(600), &mut state)
        });
        let mut reply = None;
        for _ in 0..100 {
            if sock.exists() {
                reply = std::os::unix::net::UnixStream::connect(&sock).ok();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut stream = reply.expect("server socket");
        use std::io::{Read, Write};
        stream
            .write_all(request(work.path(), "merge").as_bytes())
            .unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("OK\n1. a.md"), "{out}");
        assert!(server.join().unwrap().is_ok());
        assert!(!sock.exists());
    }
}
