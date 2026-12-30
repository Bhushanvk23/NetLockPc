use std::env;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

const UAC_MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="NetLockPC" type="win32"/>
  <description>NetLock PC - Offline Per-App Windows Firewall</description>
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
    println!("cargo:rerun-if-changed=assets/netlock.ico");

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let asset_ico = manifest_dir.join("assets").join("netlock.ico");
        let ico_path = if asset_ico.exists() {
            asset_ico
        } else {
            let generated = out_dir.join("netlock.ico");
            write_minimal_ico(&generated);
            generated
        };

        let is_release = env::var("PROFILE").as_deref() == Ok("release");
        let mut rc_content = format!("1 ICON \"{}\"\n", ico_path.to_string_lossy().replace('\\', "/"));

        // Embed UAC requireAdministrator manifest via rc.exe on release builds
        // (skip in debug so `cargo test` runs without UAC os error 740).
        if is_release {
            let manifest_path = out_dir.join("netlock.manifest");
            std::fs::write(&manifest_path, UAC_MANIFEST_XML).expect("write manifest");
            rc_content.push_str(&format!(
                "1 24 \"{}\"\n",
                manifest_path.to_string_lossy().replace('\\', "/")
            ));
            // Prevent link.exe from generating a conflicting default manifest
            println!("cargo:rustc-link-arg=/MANIFEST:NO");
        }

        let rc_path = out_dir.join("netlock.rc");
        let res_path = out_dir.join("netlock.res");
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
                } else {
                    println!("cargo:warning=rc.exe failed to compile netlock.res");
                }
            }
        } else {
            println!("cargo:warning=rc.exe not found; embedded icon/manifest resource skipped");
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

fn write_minimal_ico(path: &PathBuf) {
    const W: usize = 32;
    const H: usize = 32;
    let mut pixels = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let py = H - 1 - y;
            let fx = (x as f32 + 0.5) / W as f32;
            let fy = (py as f32 + 0.5) / H as f32;
            let dist = ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)).sqrt();
            let idx = (y * W + x) * 4;
            if dist <= 0.48 {
                pixels[idx] = 0x22;
                pixels[idx + 1] = 0x17;
                pixels[idx + 2] = 0x0F;
                pixels[idx + 3] = 0xFF;
            }
        }
    }
    let and_mask = vec![0u8; ((W + 31) / 32) * 4 * H];
    let bmp_size = 40 + pixels.len() + and_mask.len();
    let mut f = File::create(path).expect("create ico");
    f.write_all(&0u16.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&[W as u8, H as u8, 0, 0]).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&32u16.to_le_bytes()).unwrap();
    f.write_all(&(bmp_size as u32).to_le_bytes()).unwrap();
    f.write_all(&22u32.to_le_bytes()).unwrap();
    f.write_all(&40u32.to_le_bytes()).unwrap();
    f.write_all(&(W as i32).to_le_bytes()).unwrap();
    f.write_all(&((H * 2) as i32).to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&32u16.to_le_bytes()).unwrap();
    f.write_all(&0u32.to_le_bytes()).unwrap();
    f.write_all(&((pixels.len() + and_mask.len()) as u32).to_le_bytes()).unwrap();
    f.write_all(&[0u8; 16]).unwrap();
    f.write_all(&pixels).unwrap();
    f.write_all(&and_mask).unwrap();
}
