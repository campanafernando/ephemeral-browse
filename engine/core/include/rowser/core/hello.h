// Copyright 2026 Rowser contributors. Minimal scaffold (P6-04).
// Deliberately free of Chromium headers so the scaffold compiles standalone
// (cargo/cxx harness and CMake) before any //content checkout exists.
#pragma once

#include <cstdint>
#include <string>

namespace rowser::core {

// C++ -> caller: plain greeting used by the hello-world bridge tests.
std::string Greeting(const std::string& name);

// Pure integer helper; exercised from both C++ (gtest/CMake) and Rust (cxx).
std::int32_t Add(std::int32_t a, std::int32_t b);

}  // namespace rowser::core
