// Copyright 2026 Rowser contributors. Minimal scaffold (P6-04).
#pragma once

#include <cstdint>

// `rust/cxx.h` is provided by cxx-build on the include path. cxx maps
// Rust `&str` -> `::rust::Str` and `String` -> `::rust::String`, so the
// C++ declarations must use those types exactly (the generated shim
// assigns them to function pointers of those types).
#include "rust/cxx.h"

// Declarations matching the cxx::bridge in ../src/lib.rs, which uses
// #[namespace = "ffi"] so these symbols live in namespace ffi.
namespace ffi {

::rust::String cpp_greeting(::rust::Str name);
std::int32_t cpp_add(std::int32_t a, std::int32_t b);
::rust::String cpp_call_rust_echo(::rust::Str msg);
std::int32_t cpp_call_rust_sum(std::int32_t a, std::int32_t b);

}  // namespace ffi
