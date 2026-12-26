use std::path::{Path, PathBuf};
use std::process::Command;

pub const UNIT: &str = "kf-perf-guard";

pub struct Unit<'a> {
    pub bin: &'a Path,
    pub repo: &'a Path,
    pub vault: &'a Path,
    pub tools: &'a Path,
}

pub fn service(unit: &Unit) -> String {
    format!(
        "[Unit]\nDescription=kf performance regression guard\n\n[Service]\nType=oneshot\nNice=10\nWorkingDirectory={vault}\nEnvironment=\"PATH={tools}:/usr/local/bin:/usr/bin\"\nExecStart=\"{bin}\" perf guard --repo \"{repo}\" --vault \"{vault}\"\n",
        bin = unit.bin.display(),
        repo = unit.repo.display(),
        vault = unit.vault.display(),
        tools = unit.tools.display(),
    )
}

pub fn tool_dir(name: &str, search: &std::ffi::OsStr) -> Result<PathBuf, String> {
    std::env::split_paths(search)
        .find(|dir| dir.join(name).is_file())
        .ok_or_else(|| format!("{name} is not on PATH"))
}

pub fn check_vault(bin: &Path, vault: &Path) -> Result<(), String> {
    let out = Command::new(bin)
        .arg("sp-list")
        .current_dir(vault)
        .output()
        .map_err(|e| format!("{}: {e}", bin.display()))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{} is not a usable vault, pass --vault: {}",
        vault.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    ))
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

pub fn install(unit: &Unit, calendar: &str) -> Result<String, String> {
    let dir = unit_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{UNIT}.service")), service(unit))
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
