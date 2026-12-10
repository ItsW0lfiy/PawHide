fn main() {
    println!("cargo:rerun-if-changed=assets/PawHide.ico");
    println!("cargo:rerun-if-changed=src/agent.rs");
    #[cfg(windows)]
    {
        build_agent();
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/PawHide.ico");
        res.set("ProductName", "PawHide");
        res.set("FileDescription", "PawHide Command Line Utility");
        res.compile()
            .expect("could not embed PawHide's icon in pawhide.exe");
    }
}

#[cfg(windows)]
fn build_agent() {
    use std::{
        collections::hash_map::DefaultHasher,
        env, fs,
        hash::{Hash, Hasher},
        path::PathBuf,
        process::Command,
    };
    let target = env::var("TARGET").expect("Cargo TARGET");
    assert_eq!(
        target, "x86_64-pc-windows-msvc",
        "PawHide currently requires the x64 Windows MSVC target"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let dll = out.join("pawhide_agent.dll");
    // A standalone compilation avoids recursive Cargo, a second manifest, and
    // dependency ordering issues when Cargo installs only the binary target.
    let status = Command::new(env::var_os("RUSTC").expect("Cargo RUSTC"))
        .args([
            "--crate-name",
            "pawhide_agent",
            "--crate-type",
            "cdylib",
            "--edition=2024",
            "--target",
            &target,
            "-C",
            "opt-level=2",
            "-C",
            "debuginfo=0",
            "src/agent.rs",
            "-o",
        ])
        .arg(&dll)
        .status()
        .expect("could not launch rustc for PawHide's native component");
    assert!(status.success(), "native component compilation failed");
    let bytes = fs::read(&dll).expect("could not read compiled native component");
    assert!(bytes.starts_with(b"MZ"), "invalid native component");
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    // The fingerprint is a cache key, not an integrity/security claim.
    // The runtime verifies the full contents before use.
    println!("cargo:rustc-env=PAWHIDE_AGENT_KEY={:016x}", hash.finish());
}
