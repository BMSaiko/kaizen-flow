use std::io::Read;
use std::time::Duration;

const IDLE_LIMIT: Duration = Duration::from_secs(3);

pub fn read_bounded() -> Vec<u8> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match std::io::stdin().read(&mut chunk) {
                Ok(n) if n > 0 => {
                    if tx.send(chunk[..n].to_vec()).is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    });
    let mut buf = Vec::new();
    while let Ok(part) = rx.recv_timeout(IDLE_LIMIT) {
        buf.extend(part);
    }
    buf
}
