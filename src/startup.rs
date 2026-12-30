use std::env;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const TASK_NAME: &str = "NetLock Firewall";

pub fn set_start_with_windows(enable: bool) -> Result<(), String> {
    if enable {
        let exe = env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
        let task_run = format!("\"{}\" --background", exe.display());
        let output = Command::new("schtasks.exe")
            .args([
                "/Create",
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/TN",
                TASK_NAME,
                "/TR",
                &task_run,
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to run schtasks: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("schtasks failed: {}", err.trim()));
        }
    } else {
        let output = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to run schtasks: {e}"))?;
        // Ignore error if task did not exist
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).to_lowercase();
            if !err.contains("cannot find") && !err.contains("does not exist") {
                return Err(format!("schtasks delete failed: {}", err.trim()));
            }
        }
    }
    Ok(())
}
