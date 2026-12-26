use std::path::{Path, PathBuf};
use std::process::Command;

pub const UNIT: &str = "kf-perf-guard";

pub fn service(bin: &Path, repo: &Path) -> String {
    format!(
        "[Unit]\nDescription=kf performance regression guard\n\n[Service]\nType=oneshot\nNice=10\nExecStart=\"{}\" perf guard --repo \"{}\"\n",
        bin.display(),
        repo.display()
    )
}

pub fn timer(calendar: &str) -> String {
    format!(
        "[Unit]\nDescription=Schedule the kf performance regression guard\n\n[Timer]\nOnCalendar={calendar}\nPersistent=true\nRandomizedDelaySec=15m\n\n[Install]\nWantedBy=timers.target\n"
    )
}

fn unit_dir() -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    Ok(Path::new(&home).join(".config/systemd/user"))
}

pub fn install(bin: &Path, repo: &Path, calendar: &str) -> Result<String, String> {
    let dir = unit_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{UNIT}.service")), service(bin, repo))
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{UNIT}.timer")), timer(calendar))
        .map_err(|e| e.to_string())?;
    let timer_name = format!("{UNIT}.timer");
    for args in [
        vec!["--user", "daemon-reload"],
        vec!["--user", "enable", "--now", &timer_name],
    ] {
        let ok = Command::new("systemctl")
            .args(&args)
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if !ok {
            return Err(format!("systemctl {} failed", args.join(" ")));
        }
    }
    Ok(format!("enabled {timer_name} ({calendar})\n"))
}
