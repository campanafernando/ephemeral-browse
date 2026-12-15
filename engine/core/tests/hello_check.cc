// Copyright 2026 Rowser contributors. Minimal scaffold (P6-04).
// Standalone check (CMake/scripts/build-cmake.sh): same assertions as the
// gtest file, without a gtest dependency. Returns non-zero on failure.
#include <iostream>

#include "rowser/core/hello.h"

int main() {
  bool ok = true;
  if (rowser::core::Greeting("rowser") != "hello from cpp: rowser") {
    std::cerr << "FAIL Greeting\n";
    ok = false;
  }
  if (rowser::core::Add(2, 3) != 5) {
    std::cerr << "FAIL Add(2,3)\n";
    ok = false;
  }
  if (ok) {
    std::cout << "hello_check: PASS\n";
  }
  return ok ? 0 : 1;
}
