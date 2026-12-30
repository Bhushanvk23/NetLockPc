use std::env;
use std::path::{Path, PathBuf};

const UAC_MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="NetLockPCSetup" type="win32"/>
  <description>NetLock PC Setup</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../NetLockPC.exe");
    println!("cargo:rerun-if-changed=../assets/netlock.ico");

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let ico_path = manifest_dir.join("..").join("assets").join("netlock.ico");

        let mut rc_content = String::new();
        if ico_path.exists() {
            rc_content.push_str(&format!(
                "1 ICON \"{}\"\n",
                ico_path.to_string_lossy().replace('\\', "/")
            ));
        }

        if env::var("PROFILE").as_deref() == Ok("release") {
            let manifest_path = out_dir.join("setup.manifest");
            std::fs::write(&manifest_path, UAC_MANIFEST_XML).expect("write manifest");
            rc_content.push_str(&format!(
                "1 24 \"{}\"\n",
                manifest_path.to_string_lossy().replace('\\', "/")
            ));
            println!("cargo:rustc-link-arg=/MANIFEST:NO");
        }

        if !rc_content.is_empty() {
            let rc_path = out_dir.join("setup.rc");
            let res_path = out_dir.join("setup.res");
            std::fs::write(&rc_path, rc_content).expect("write rc");
            if let Some(rc_exe) = find_rc_exe() {
                if let Ok(status) = std::process::Command::new(&rc_exe)
                    .args(["/nologo", "/fo"])
                    .arg(&res_path)
                    .arg(&rc_path)
                    .status()
                {
                    if status.success() && res_path.exists() {
                        println!("cargo:rustc-link-arg={}", res_path.display());
                    }
                }
            }
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if std::process::Command::new("rc.exe")
        .arg("/?")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
    {
        return Some(PathBuf::from("rc.exe"));
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(kits_bin).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("x64").join("rc.exe").exists())
        .collect();
    versions.sort();
    versions.pop().map(|v| v.join("x64").join("rc.exe"))
}
