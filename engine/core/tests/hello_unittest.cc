// Copyright 2026 Rowser contributors. Minimal scaffold (P6-04).
// Runs under Chromium GN/gtest (`gn test //rowser/core:hello_unittests`)
// when this tree is overlaid as //rowser inside a Chromium checkout.
// Standalone (no Chromium/gtest) equivalent: hello_check.cc via CMake.
#include "rowser/core/hello.h"

#include "testing/gtest/include/gtest/gtest.h"

TEST(RowserCoreHello, Greeting) {
  EXPECT_EQ(rowser::core::Greeting("rowser"), "hello from cpp: rowser");
}

TEST(RowserCoreHello, Add) {
  EXPECT_EQ(rowser::core::Add(2, 3), 5);
  EXPECT_EQ(rowser::core::Add(-1, 1), 0);
}
