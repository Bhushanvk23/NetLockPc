use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub firewall_enabled: bool,
    pub show_system_apps: bool,
    pub guide_dismissed: bool,
    pub start_with_windows: bool,
    pub dark_mode: bool,
    /// Lowercase normalized path -> display-cased normalized path
    blocked_map: BTreeMap<String, String>,
    /// Apps ever blocked (kept after unblocking for quick toggling in History)
    history_map: BTreeMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            firewall_enabled: false,
            show_system_apps: false,
            guide_dismissed: false,
            start_with_windows: false,
            dark_mode: true,
            blocked_map: BTreeMap::new(),
            history_map: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        let appdata = env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("NetLock").join("config.cfg"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let self_exe = current_exe_normalized();
        Self::parse_str(&content, self_exe.as_deref())
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "APPDATA not set",
            ));
        };
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = path.with_extension("cfg.tmp");
        let serialized = self.serialize();
        fs::write(&tmp_path, serialized.as_bytes())?;
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    pub fn parse_str(input: &str, self_exe_lower: Option<&str>) -> Self {
        let mut cfg = Self::default();
        for raw_line in input.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            match key {
                "firewall_enabled" => cfg.firewall_enabled = parse_bool(val),
                "show_system_apps" => cfg.show_system_apps = parse_bool(val),
                "guide_dismissed" => cfg.guide_dismissed = parse_bool(val),
                "start_with_windows" => cfg.start_with_windows = parse_bool(val),
                "dark_mode" => cfg.dark_mode = parse_bool(val),
                "blocked" => {
                    cfg.insert_blocked_with_self(val, self_exe_lower);
                }
                "history" => {
                    cfg.insert_history_with_self(val, self_exe_lower);
                }
                _ => {}
            }
        }
        if cfg.blocked_map.is_empty() {
            cfg.firewall_enabled = false;
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("# NetLock PC Configuration (UTF-8)\n");
        out.push_str("firewall_enabled=");
        out.push_str(if self.firewall_enabled && !self.blocked_map.is_empty() {
            "true\n"
        } else {
            "false\n"
        });
        out.push_str("show_system_apps=");
        out.push_str(if self.show_system_apps { "true\n" } else { "false\n" });
        out.push_str("guide_dismissed=");
        out.push_str(if self.guide_dismissed { "true\n" } else { "false\n" });
        out.push_str("start_with_windows=");
        out.push_str(if self.start_with_windows { "true\n" } else { "false\n" });
        out.push_str("dark_mode=");
        out.push_str(if self.dark_mode { "true\n" } else { "false\n" });
        for path in self.blocked_map.values() {
            out.push_str("blocked=");
            out.push_str(path);
            out.push('\n');
        }
        for path in self.history_map.values() {
            out.push_str("history=");
            out.push_str(path);
            out.push('\n');
        }
        out
    }

    pub fn blocked_paths(&self) -> Vec<String> {
        self.blocked_map.values().cloned().collect()
    }

    pub fn blocked_count(&self) -> usize {
        self.blocked_map.len()
    }

    pub fn is_blocked(&self, path: &str) -> bool {
        let key = normalize_exe_key(path);
        !key.is_empty() && self.blocked_map.contains_key(&key)
    }

    pub fn is_in_history(&self, path: &str) -> bool {
        let key = normalize_exe_key(path);
        !key.is_empty()
            && (self.history_map.contains_key(&key) || self.blocked_map.contains_key(&key))
    }

    pub fn all_tracked_paths(&self) -> Vec<String> {
        let mut combined = self.history_map.clone();
        for (k, v) in &self.blocked_map {
            combined.entry(k.clone()).or_insert_with(|| v.clone());
        }
        combined.into_values().collect()
    }

    /// Returns true if inserted, false if rejected (invalid, non-exe, or self exe).
    pub fn add_blocked(&mut self, path: &str) -> bool {
        let self_exe = current_exe_normalized();
        self.insert_blocked_with_self(path, self_exe.as_deref())
    }

    fn insert_blocked_with_self(&mut self, path: &str, self_exe_lower: Option<&str>) -> bool {
        let Some(clean) = normalize_exe_display(path) else {
            return false;
        };
        let key = clean.to_lowercase();
        if let Some(self_key) = self_exe_lower {
            if key == self_key {
                return false;
            }
        }
        self.history_map.insert(key.clone(), clean.clone());
        self.blocked_map.insert(key, clean);
        true
    }

    fn insert_history_with_self(&mut self, path: &str, self_exe_lower: Option<&str>) -> bool {
        let Some(clean) = normalize_exe_display(path) else {
            return false;
        };
        let key = clean.to_lowercase();
        if let Some(self_key) = self_exe_lower {
            if key == self_key {
                return false;
            }
        }
        self.history_map.insert(key, clean);
        true
    }

    pub fn remove_blocked(&mut self, path: &str) -> bool {
        let key = normalize_exe_key(path);
        let removed = self.blocked_map.remove(&key).is_some();
        if self.blocked_map.is_empty() {
            self.firewall_enabled = false;
        }
        removed
    }

    pub fn clear_blocked(&mut self) {
        self.blocked_map.clear();
        self.firewall_enabled = false;
    }

    /// Safety guard: never enable firewall with an empty blocked list.
    /// Returns true if state changed to enabled, false if prevented.
    pub fn set_firewall_enabled(&mut self, enabled: bool) -> bool {
        if enabled && self.blocked_map.is_empty() {
            self.firewall_enabled = false;
            return false;
        }
        self.firewall_enabled = enabled;
        true
    }
}

fn parse_bool(val: &str) -> bool {
    matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub fn normalize_exe_display(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace('/', "\\");
    // Must be an absolute Windows drive path or UNC path ending with .exe
    let is_abs = (normalized.len() >= 3
        && normalized.as_bytes()[1] == b':'
        && normalized.as_bytes()[2] == b'\\')
        || normalized.starts_with("\\\\");
    if !is_abs {
        return None;
    }
    if !normalized.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    Some(normalized)
}

pub fn normalize_exe_key(raw: &str) -> String {
    normalize_exe_display(raw)
        .map(|s| s.to_lowercase())
        .unwrap_or_default()
}

pub fn current_exe_normalized() -> Option<String> {
    let exe = env::current_exe().ok()?;
    let s = exe.to_string_lossy();
    normalize_exe_display(&s).map(|p| p.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_save_load_dedup_and_corrupt_lines() {
        let input = "\
# comment
invalid_line_without_equals
firewall_enabled=true
show_system_apps=1
guide_dismissed=yes
unknown_key=123
blocked=C:\\Program Files\\App\\app.exe
blocked=\"c:/program files/app/app.exe\"
blocked=relative\\path.exe
blocked=C:\\NotAnExe\\file.txt
blocked=C:\\Tools\\curl.exe
";
        let cfg = AppConfig::parse_str(input, Some("c:\\netlock\\netlock_pc.exe"));
        assert!(cfg.firewall_enabled);
        assert!(cfg.show_system_apps);
        assert!(cfg.guide_dismissed);
        assert!(!cfg.start_with_windows);
        assert_eq!(cfg.blocked_count(), 2);
        assert!(cfg.is_blocked("C:\\PROGRAM FILES\\APP\\APP.EXE"));
        assert!(cfg.is_blocked("C:\\Tools\\curl.exe"));

        let tmp = env::temp_dir().join("netlock_test_config.cfg");
        cfg.save_to(&tmp).expect("save config");
        let loaded_str = fs::read_to_string(&tmp).expect("read config");
        let _ = fs::remove_file(&tmp);
        let reloaded = AppConfig::parse_str(&loaded_str, Some("c:\\netlock\\netlock_pc.exe"));
        assert_eq!(reloaded.blocked_count(), 2);
        assert!(reloaded.firewall_enabled);
    }

    #[test]
    fn safety_self_exe_never_blocked_and_empty_prevents_enable() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.set_firewall_enabled(true));
        assert!(!cfg.firewall_enabled);

        let inserted_self = cfg.insert_blocked_with_self(
            "C:\\NetLock\\NetLock_PC.exe",
            Some("c:\\netlock\\netlock_pc.exe"),
        );
        assert!(!inserted_self);
        assert_eq!(cfg.blocked_count(), 0);

        assert!(cfg.insert_blocked_with_self(
            "C:\\Windows\\System32\\curl.exe",
            Some("c:\\netlock\\netlock_pc.exe"),
        ));
        assert!(cfg.set_firewall_enabled(true));
        assert!(cfg.firewall_enabled);

        cfg.remove_blocked("C:\\Windows\\System32\\curl.exe");
        assert!(!cfg.firewall_enabled);
        assert!(cfg.is_in_history("C:\\Windows\\System32\\curl.exe"));
    }
}
