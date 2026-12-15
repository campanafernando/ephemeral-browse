# Copyright 2026 Rowser contributors. Minimal scaffold (P6-04).
# Standalone C++ core check only. The cxx bridge is built/tested through
# Cargo (engine/rust/rowser-ffi), which drives the same C++ sources via
# cxx-build/cc with the host C++ compiler -- no CMake/Rust toolchain
# either way is required by the other path.
cmake_minimum_required(VERSION 3.20)
project(rowser_engine_scaffold CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(rowser_core STATIC core/src/hello.cc)
target_include_directories(rowser_core PUBLIC core/include)

enable_testing()
add_executable(hello_check core/tests/hello_check.cc)
target_link_libraries(hello_check PRIVATE rowser_core)
add_test(NAME hello_check COMMAND hello_check)
