//! Minimal bidirectional `cxx::bridge` hello-world (P6-04 scaffold).
//!
//! Directions proved by the tests in `tests/bridge.rs`:
//! - Rust -> C++: [`ffi::cpp_greeting`] / [`ffi::cpp_add`] (C++ in `cpp/`).
//! - C++ -> Rust: `cpp_call_rust_echo` / `cpp_call_rust_sum` are implemented
//!   in C++ and call back into [`rust_echo`] / [`rust_sum`] below, which are
//!   exposed to C++ through the `extern "Rust"` block.
//!
//! No explicit `unsafe` operations in Rust bodies. The only `unsafe`
//! token is the `unsafe extern "C++"` block required by edition 2024 /
//! cxx: Safety: the included header (`cpp/hello_bridge.h`) is a local,
//! trusted declaration of the C++ functions implemented in
//! `cpp/hello_bridge.cc`; signatures match the bridge exactly and all
//! types crossing the bridge are cxx-supported owned/`&str` values.

#[cxx::bridge]
pub mod ffi {
    // Safety: see crate docs above. Local header, local implementation,
    // exact signature match, no raw pointers cross this boundary.
    // `#[namespace = "ffi"]` puts the C++ symbols in namespace ffi,
    // matching cpp/hello_bridge.h (cxx defaults to the global namespace).
    #[namespace = "ffi"]
    unsafe extern "C++" {
        include!("cpp/hello_bridge.h");

        /// Implemented in C++ (`cpp/hello_bridge.cc`), calls Rowser core.
        fn cpp_greeting(name: &str) -> String;
        /// Implemented in C++ (`cpp/hello_bridge.cc`), calls Rowser core.
        fn cpp_add(a: i32, b: i32) -> i32;
        /// Implemented in C++: calls back into `rust_echo` (C++ -> Rust).
        fn cpp_call_rust_echo(msg: &str) -> String;
        /// Implemented in C++: calls back into `rust_sum` (C++ -> Rust).
        fn cpp_call_rust_sum(a: i32, b: i32) -> i32;
    }

    #[namespace = "ffi"]
    extern "Rust" {
        /// Implemented below; callable from C++ through the generated header.
        fn rust_echo(msg: &str) -> String;
        /// Implemented below; callable from C++ through the generated header.
        fn rust_sum(a: i32, b: i32) -> i32;
    }
}

/// Rust function exposed to C++ (`extern "Rust"` in the bridge).
pub fn rust_echo(msg: &str) -> String {
    format!("rust-echo: {msg}")
}

/// Rust function exposed to C++ (`extern "Rust"` in the bridge).
pub fn rust_sum(a: i32, b: i32) -> i32 {
    a + b
}
