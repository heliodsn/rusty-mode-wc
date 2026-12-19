use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ico = Path::new("assets/app.ico");
    let rc = Path::new("assets/app.rc");
    if !ico.exists() || !rc.exists() {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR definido pelo Cargo"));
    let res_file = out_dir.join("app.res");

    let rc_exe = find_rc_exe();
    let Some(rc_bin) = rc_exe else {
        println!("cargo:warning=rc.exe não encontrado; executável será compilado sem ícone embutido");
        return;
    };

    let status = Command::new(&rc_bin)
        .args([
            "/nologo",
            "/fo",
            &res_file.to_string_lossy(),
            &rc.to_string_lossy(),
        ])
        .status();

    match status {
        Ok(s) if s.success() && res_file.exists() => {
            println!("cargo:rustc-link-arg-bins={}", res_file.display());
        }
        Ok(s) => {
            println!("cargo:warning=rc.exe retornou status {s}; executável será compilado sem ícone embutido");
        }
        Err(err) => {
            println!("cargo:warning=falha ao executar rc.exe ({err}); executável será compilado sem ícone embutido");
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(output) = Command::new("where").arg("rc.exe").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(first) = text.lines().next() {
                let p = PathBuf::from(first.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.exists())
            .collect();
        versions.sort();
        return versions.pop();
    }

    None
}
