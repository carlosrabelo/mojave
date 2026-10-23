fn main() {
    let qt = pkg_config::Config::new()
        .probe("Qt6Widgets")
        .expect("Qt6Widgets");
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut build = cxx_build::bridge("src/lib.rs");
    build
        .file("src/shell.cpp")
        .std("c++17")
        .flag_if_supported("-fPIC")
        .include(manifest.join("src"));
    for path in &qt.include_paths {
        build.include(path);
    }
    for (name, value) in &qt.defines {
        build.define(name, value.as_deref());
    }
    build.compile("mojave-qt-shell");
    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=src/shell.h");
    println!("cargo:rerun-if-changed=src/shell.cpp");
}
