//! Builds Giac into the app when `GIAC_WORKER` names the worker .exe (the
//! Windows and macOS CI builds do). Without it the app works the same, with Solve
//! using only its own algebra.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(giac)");
    // The calculator window runs on Windows (WebView2) and macOS (WKWebView);
    // elsewhere only the command-line tools are built.
    println!("cargo::rustc-check-cfg=cfg(gui)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os == "windows" || os == "macos" {
        println!("cargo::rustc-cfg=gui");
    }
    // PYTHON_ZIP names python/pack.py's zip (Python, numpy, scipy) to
    // build in, for script rows.
    println!("cargo::rustc-check-cfg=cfg(python)");
    println!("cargo::rerun-if-env-changed=PYTHON_ZIP");
    if let Some(path) = std::env::var_os("PYTHON_ZIP") {
        let path = std::path::PathBuf::from(path);
        if path.is_file() {
            println!("cargo::rerun-if-changed={}", path.display());
            println!("cargo::rustc-cfg=python");
            println!("cargo::rustc-env=PYTHON_ZIP_PATH={}", path.display());
        } else {
            println!(
                "cargo::warning=PYTHON_ZIP is set but {} doesn't exist; building without Python",
                path.display()
            );
        }
    }
    println!("cargo::rerun-if-env-changed=GIAC_WORKER");
    if let Some(path) = std::env::var_os("GIAC_WORKER") {
        let path = std::path::PathBuf::from(path);
        if path.is_file() {
            println!("cargo::rerun-if-changed={}", path.display());
            println!("cargo::rustc-cfg=giac");
            println!("cargo::rustc-env=GIAC_WORKER_PATH={}", path.display());
        } else {
            println!(
                "cargo::warning=GIAC_WORKER is set but {} doesn't exist; building without Giac",
                path.display()
            );
        }
    }
}
