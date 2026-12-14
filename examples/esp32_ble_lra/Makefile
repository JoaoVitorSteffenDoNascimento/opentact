ROOT := ../..
CC ?= cc
CFLAGS := -std=c99 -O2 -Wall -Wextra -pedantic -Werror -I$(ROOT)/include

UNAME_S := $(shell uname -s)
ifeq ($(UNAME_S),Darwin)
  LDFLAGS := -lm -lpthread
else
  LDFLAGS := -lm -lpthread -ldl
endif

FFI_LIB := $(ROOT)/target/release/libopentact_ffi.a
TARGET := opentact_ble_host_sim

.PHONY: all test run clean FORCE

all: $(TARGET)

$(FFI_LIB): FORCE
	cargo build --manifest-path $(ROOT)/Cargo.toml -p opentact-ffi --release

FORCE:

$(TARGET): host_sim.c $(FFI_LIB)
	$(CC) $(CFLAGS) host_sim.c $(FFI_LIB) $(LDFLAGS) -o $(TARGET)

run: $(TARGET)
	./$(TARGET)

test: run

clean:
	rm -f $(TARGET)
