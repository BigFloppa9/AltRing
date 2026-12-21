fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        // значок и сведения о версии (свойства exe) берутся из Cargo.toml
        let v = std::env::var("CARGO_PKG_VERSION").unwrap();
        let n: Vec<u32> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        let icon = format!("{}/icon.ico", std::env::var("CARGO_MANIFEST_DIR").unwrap()).replace('\\', "/");
        let dir = std::env::var("OUT_DIR").unwrap();
        let rc = format!("1 ICON \"{icon}\"\n1 VERSIONINFO\nFILEVERSION {a},{b},{c},0\nPRODUCTVERSION {a},{b},{c},0\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904B0\"\n  BEGIN\n   VALUE \"ProductName\", \"AltRing\\0\"\n   VALUE \"FileDescription\", \"AltRing\\0\"\n   VALUE \"InternalName\", \"AltRing\\0\"\n   VALUE \"OriginalFilename\", \"AltRing.exe\\0\"\n   VALUE \"FileVersion\", \"{v}\\0\"\n   VALUE \"ProductVersion\", \"{v}\\0\"\n  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x409, 1200\n END\nEND\n",
            a = n[0], b = n.get(1).unwrap_or(&0), c = n.get(2).unwrap_or(&0));
        let (src, obj) = (format!("{dir}/app.rc"), format!("{dir}/app.o"));
        std::fs::write(&src, rc).unwrap();
        assert!(std::process::Command::new("x86_64-w64-mingw32-windres").args([&src, &obj]).status().unwrap().success());
        println!("cargo:rustc-link-arg-bins={obj}");
    }
}
