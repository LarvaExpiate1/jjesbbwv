fn main() {
    println!("cargo:rerun-if-changed=pulse.rc");
    println!("cargo:rerun-if-changed=pulse.ico");
    if cfg!(windows) {
        let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("pulse.res");
        assert!(std::process::Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&path)
            .arg("pulse.rc")
            .status()
            .expect("Use an x64 Native Tools shell")
            .success());
        println!("cargo:rustc-link-arg={}", path.display());
    }
}
