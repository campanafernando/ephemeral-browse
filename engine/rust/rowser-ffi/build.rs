fn main() {
    // Bridge source + the C++ implementation that calls back into Rust.
    // The generated header (`rowser-ffi/src/lib.rs.h`) is provided by
    // cxx-build on the include path, together with the Rowser core
    // headers (../../core/include relative to this crate).
    let manifest_dir = match std::env::var_os("CARGO_MANIFEST_DIR") {
        Some(v) => std::path::PathBuf::from(v),
        None => std::path::PathBuf::from("."),
    };
    let core_include = manifest_dir.join("../../core/include");

    cxx_build::bridge("src/lib.rs")
        .file("cpp/hello_bridge.cc")
        .file(manifest_dir.join("../../core/src/hello.cc"))
        .include(&manifest_dir)
        .include(core_include)
        .compile("rowser-ffi");

    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=cpp/hello_bridge.h");
    println!("cargo:rerun-if-changed=cpp/hello_bridge.cc");
    println!("cargo:rerun-if-changed=build.rs");
}
