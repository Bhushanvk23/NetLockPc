use std::collections::{HashMap, HashSet};
use std::path::Path;

use windows::core::{BSTR, HRESULT, Result, VARIANT};
use windows::Win32::Foundation::VARIANT_TRUE;
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NetFwPolicy2, NetFwRule,
    NET_FW_ACTION_BLOCK, NET_FW_IP_PROTOCOL_ANY, NET_FW_PROFILE2_ALL,
    NET_FW_RULE_DIR_IN, NET_FW_RULE_DIR_OUT, NET_FW_RULE_DIRECTION,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};

use crate::config::{current_exe_normalized, normalize_exe_display, normalize_exe_key};

pub const FIREWALL_GROUP: &str = "NetLock Firewall";

/// Deterministic FNV-1a 64-bit hash for rule naming.
pub fn path_hex_hash(normalized_lower_path: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in normalized_lower_path.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[allow(dead_code)]
pub fn rule_names_for_path(path: &str) -> Option<(String, String)> {
    let key = normalize_exe_key(path);
    if key.is_empty() {
        return None;
    }
    let hex = path_hex_hash(&key);
    Some((format!("NetLock_OUT_{hex}"), format!("NetLock_IN_{hex}")))
}

struct ComApartmentGuard {
    should_uninit: bool,
}

impl ComApartmentGuard {
    fn enter() -> Self {
        let hr: HRESULT = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn create_policy() -> Result<INetFwPolicy2> {
    unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FirewallSyncResult {
    pub out_rules: usize,
    pub in_rules: usize,
}

/// Reconciles Windows Firewall rules in group "NetLock Firewall" with `blocked_paths`.
/// Never modifies any rule outside "NetLock Firewall".
pub fn apply_rules(blocked_paths: &[String], enabled: bool) -> Result<FirewallSyncResult> {
    let _com = ComApartmentGuard::enter();
    let policy = create_policy()?;
    let rules = unsafe { policy.Rules()? };

    if !enabled || blocked_paths.is_empty() {
        remove_all_netlock_rules(&rules)?;
        return Ok(FirewallSyncResult::default());
    }

    let self_exe = current_exe_normalized();
    // Build desired map: rule_name -> (normalized_exe_path, direction)
    let mut desired: HashMap<String, (String, NET_FW_RULE_DIRECTION)> = HashMap::new();
    let mut out_count = 0usize;
    let mut in_count = 0usize;
    for raw in blocked_paths {
        let Some(clean) = normalize_exe_display(raw) else {
            continue;
        };
        let key = clean.to_lowercase();
        if self_exe.as_deref() == Some(key.as_str()) {
            continue;
        }
        if !Path::new(&clean).exists() {
            continue;
        }
        let hex = path_hex_hash(&key);
        desired.insert(
            format!("NetLock_OUT_{hex}"),
            (clean.clone(), NET_FW_RULE_DIR_OUT),
        );
        desired.insert(format!("NetLock_IN_{hex}"), (clean, NET_FW_RULE_DIR_IN));
        out_count += 1;
        in_count += 1;
    }

    if desired.is_empty() {
        remove_all_netlock_rules(&rules)?;
        return Ok(FirewallSyncResult::default());
    }

    // Collect existing NetLock rules
    let existing = collect_netlock_rule_names(&rules)?;
    let mut existing_set: HashSet<String> = HashSet::with_capacity(existing.len());
    for name in existing {
        if !desired.contains_key(&name) {
            let b_name = BSTR::from(name.as_str());
            let _ = unsafe { rules.Remove(&b_name) };
        } else {
            existing_set.insert(name);
        }
    }

    // Add missing rules
    for (rule_name, (exe_path, direction)) in desired {
        if existing_set.contains(&rule_name) {
            continue;
        }
        add_block_rule(&rules, &rule_name, &exe_path, direction)?;
    }

    Ok(FirewallSyncResult {
        out_rules: out_count,
        in_rules: in_count,
    })
}

/// Removes every Windows Firewall rule belonging to group "NetLock Firewall".
pub fn remove_all_rules() -> Result<()> {
    let _com = ComApartmentGuard::enter();
    let policy = create_policy()?;
    let rules = unsafe { policy.Rules()? };
    remove_all_netlock_rules(&rules)
}

fn remove_all_netlock_rules(rules: &INetFwRules) -> Result<()> {
    let names = collect_netlock_rule_names(rules)?;
    for name in names {
        let b_name = BSTR::from(name.as_str());
        unsafe { rules.Remove(&b_name)? };
    }
    Ok(())
}

fn collect_netlock_rule_names(rules: &INetFwRules) -> Result<Vec<String>> {
    use windows::core::Interface;
    use windows::Win32::System::Ole::IEnumVARIANT;

    let mut out = Vec::new();
    let unk = unsafe { rules._NewEnum()? };
    let enum_var: IEnumVARIANT = unk.cast()?;

    let mut fetched = 0u32;
    let mut var = [VARIANT::default()];
    loop {
        let hr = unsafe { enum_var.Next(&mut var, &mut fetched) };
        if hr.is_err() || fetched == 0 {
            break;
        }
        if let Ok(disp) = unsafe { var[0].as_raw().Anonymous.Anonymous.Anonymous.pdispVal.as_ref() }
            .ok_or(())
            .and_then(|_| {
                let rule: Result<INetFwRule> = unsafe {
                    windows::Win32::System::Com::IDispatch::from_raw_borrowed(
                        &var[0].as_raw().Anonymous.Anonymous.Anonymous.pdispVal,
                    )
                    .map(|d| d.cast())
                    .unwrap_or(Err(windows::core::Error::empty()))
                };
                rule.map_err(|_| ())
            })
        {
            if let Ok(group) = unsafe { disp.Grouping() } {
                if group.to_string() == FIREWALL_GROUP {
                    if let Ok(name) = unsafe { disp.Name() } {
                        out.push(name.to_string());
                    }
                }
            }
        }
        // var[0] drops automatically when overwritten/reassigned
        fetched = 0;
    }

    Ok(out)
}

fn add_block_rule(
    rules: &INetFwRules,
    rule_name: &str,
    exe_path: &str,
    direction: NET_FW_RULE_DIRECTION,
) -> Result<()> {
    let rule: INetFwRule = unsafe { CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)? };
    unsafe {
        rule.SetName(&BSTR::from(rule_name))?;
        rule.SetGrouping(&BSTR::from(FIREWALL_GROUP))?;
        rule.SetDescription(&BSTR::from(
            "Blocked by NetLock PC (offline per-app firewall)",
        ))?;
        rule.SetApplicationName(&BSTR::from(exe_path))?;
        rule.SetProtocol(NET_FW_IP_PROTOCOL_ANY.0)?;
        rule.SetDirection(direction)?;
        rule.SetAction(NET_FW_ACTION_BLOCK)?;
        rule.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
        rule.SetEnabled(VARIANT_TRUE)?;
        rules.Add(&rule)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_rule_naming_and_case_insensitivity() {
        let a = rule_names_for_path("C:\\Program Files\\App\\MyApp.exe").unwrap();
        let b = rule_names_for_path("c:/program files/app/myapp.exe").unwrap();
        assert_eq!(a, b);
        assert!(a.0.starts_with("NetLock_OUT_"));
        assert!(a.1.starts_with("NetLock_IN_"));
        assert_ne!(a.0, a.1);
    }
}
