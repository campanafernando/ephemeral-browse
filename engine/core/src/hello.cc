// Copyright 2026 Rowser contributors. Minimal scaffold (P6-04).
#include "rowser/core/hello.h"

namespace rowser::core {

std::string Greeting(const std::string& name) {
  return "hello from cpp: " + name;
}

std::int32_t Add(std::int32_t a, std::int32_t b) {
  return a + b;
}

}  // namespace rowser::core
