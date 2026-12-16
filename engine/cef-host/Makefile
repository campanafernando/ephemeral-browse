# Reproducible build for the Rowser CEF content-host spike.
#
# Needs an unpacked prebuilt CEF distribution (CEF_ROOT, with include/ and
# Release/libcef.so) and the matching prebuilt wrapper archive (CEF_WRAPPER,
# holding libcef_dll_wrapper.a). Nothing is downloaded here.
#
# Example (measured environment):
#   make CEF_ROOT=/tmp/opencode/p6-02-cef/cef_binary_..._linux64 \
#        CEF_WRAPPER=/tmp/opencode/p6-02-cef/wrapper-build \
#        OUT=/tmp/opencode/f8-cef-host-build/cef-host

CEF_ROOT ?=
CEF_WRAPPER ?=
CXX ?= g++
OUT ?= out/cef-host
# No -DNDEBUG: the prebuilt libcef_dll_wrapper.a is a DCHECK-enabled build, and
# the ref-counted base class layout depends on DCHECK_IS_ON; mixing them is an
# ODR/ABI mismatch (observed as a bogus "deleted without calling Release").
CXXFLAGS ?= -std=c++20 -O2 -g0 -DWRAPPING_CEF_SHARED -I$(CEF_ROOT)
LDFLAGS ?=
LIBS = $(CEF_WRAPPER)/libcef_dll_wrapper.a -L$(CEF_ROOT)/Release -lcef -lpthread -ldl -Wl,-rpath,$(CEF_ROOT)/Release

.PHONY: all check clean

all: $(OUT)

check:
	@test -n "$(CEF_ROOT)" && test -d "$(CEF_ROOT)" || { echo "CEF_ROOT must point to an unpacked prebuilt CEF distribution" >&2; exit 2; }
	@test -n "$(CEF_WRAPPER)" && test -f "$(CEF_WRAPPER)/libcef_dll_wrapper.a" || { echo "CEF_WRAPPER must hold the prebuilt libcef_dll_wrapper.a" >&2; exit 2; }

$(OUT): main.cc
	@test -n "$(CEF_ROOT)" && test -d "$(CEF_ROOT)" || { echo "CEF_ROOT must point to an unpacked prebuilt CEF distribution" >&2; exit 2; }
	@test -n "$(CEF_WRAPPER)" && test -f "$(CEF_WRAPPER)/libcef_dll_wrapper.a" || { echo "CEF_WRAPPER must hold the prebuilt libcef_dll_wrapper.a" >&2; exit 2; }
	@mkdir -p $(dir $(OUT))
	$(CXX) $(CXXFLAGS) $(LDFLAGS) -o $(OUT) main.cc $(LIBS)

clean:
	rm -rf out
