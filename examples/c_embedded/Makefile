ROOT := ../..
CC ?= cc
CFLAGS := -std=c99 -O2 -Wall -Wextra -pedantic -I$(ROOT)/include -I.

UNAME_S := $(shell uname -s)
ifeq ($(UNAME_S),Darwin)
  LDFLAGS := -lm -lpthread
else
  LDFLAGS := -lm -lpthread -ldl
endif

FFI_LIB := $(ROOT)/target/release/libopentact_ffi.a
TARGET := opentact_c_embedded

.PHONY: all run clean

all: $(TARGET)

$(FFI_LIB):
	cargo build --manifest-path $(ROOT)/Cargo.toml -p opentact-ffi --release

$(TARGET): main.c desk_interaction_asset.h $(FFI_LIB)
	$(CC) $(CFLAGS) main.c $(FFI_LIB) $(LDFLAGS) -o $(TARGET)

run: $(TARGET)
	./$(TARGET)

clean:
	rm -f $(TARGET)
