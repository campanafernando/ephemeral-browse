//! Bidirectional cxx bridge tests (P6-04). Run: `cargo test` in this crate.
//! No `unwrap`/`expect`: failures surface as assertion mismatches.

use rowser_ffi::ffi::{cpp_add, cpp_call_rust_echo, cpp_call_rust_sum, cpp_greeting};

#[test]
fn rust_calls_cpp_greeting() {
    assert_eq!(cpp_greeting("rowser"), "hello from cpp: rowser");
}

#[test]
fn rust_calls_cpp_add() {
    assert_eq!(cpp_add(2, 3), 5);
    assert_eq!(cpp_add(-1, 1), 0);
}

#[test]
fn cpp_calls_rust_echo() {
    // cpp_call_rust_echo is implemented in C++ and calls rust_echo.
    assert_eq!(cpp_call_rust_echo("ping"), "rust-echo: ping");
}

#[test]
fn cpp_calls_rust_sum() {
    assert_eq!(cpp_call_rust_sum(20, 22), 42);
}

#[test]
fn rust_direct_echo_and_sum() {
    assert_eq!(rowser_ffi::rust_echo("direct"), "rust-echo: direct");
    assert_eq!(rowser_ffi::rust_sum(1, 2), 3);
}
