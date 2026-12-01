use anyhow::{Context, Result, ensure};
use std::process::Command;

pub fn require_stopped(executable: &str) -> Result<()> {
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        Command::new("tasklist.exe")
            .args(["/FO", "CSV", "/NH"])
            .creation_flags(0x08000000)
            .output()
    };
    #[cfg(not(windows))]
    let output = Command::new("ps").args(["-A", "-o", "args="]).output();
    let output = output.context("Could not check whether Fallout 76 is running")?;
    ensure!(
        output.status.success(),
        "Could not check whether Fallout 76 is running"
    );
    let names = [
        executable,
        "Fallout76.exe",
        "Project76_GamePass.exe",
        "Project76.exe",
        "Fallout76_PTS.exe",
    ];
    let processes = String::from_utf8_lossy(&output.stdout);
    ensure!(
        !processes.trim().is_empty(),
        "Could not read the process list"
    );
    for line in processes.lines() {
        #[cfg(windows)]
        let matched = names.iter().any(|name| {
            line.split("\",\"")
                .next()
                .unwrap_or_default()
                .trim_start_matches('"')
                .eq_ignore_ascii_case(name)
        });
        #[cfg(not(windows))]
        let matched = names.iter().filter(|name| !name.is_empty()).any(|name| {
            line.to_ascii_lowercase()
                .contains(&name.to_ascii_lowercase())
        });
        ensure!(
            !matched,
            "Close Fallout 76 before switching or recovering mod profiles."
        );
    }
    Ok(())
}
