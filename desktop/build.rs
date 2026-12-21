use std::path::PathBuf;
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_out) = Command::new("where").arg("rc.exe").output() {
        if path_out.status.success() {
            if let Some(first) = String::from_utf8_lossy(&path_out.stdout).lines().next() {
                let p = PathBuf::from(first.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(&kits) {
        let mut versions: Vec<_> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("10."))
            .collect();
        versions.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
        for ver in versions {
            let candidate = ver.path().join("x64").join("rc.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/orbitaldrop.rc");
    println!("cargo:rerun-if-changed=assets/orbitaldrop.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; skipping embedded Windows EXE icon");
        return;
    };

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("orbitaldrop.res");
    let status = Command::new(rc_exe)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg("assets/orbitaldrop.rc")
        .status()
        .expect("failed to invoke rc.exe");

    if status.success() {
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    } else {
        println!("cargo:warning=rc.exe failed with status {status}; EXE icon skipped");
    }
}
