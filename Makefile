# Glyph development tasks. No external build system, no network access.
CARGO ?= cargo

.PHONY: all build test release-test fmt check fuzz bench example studio loc clean

all: build test

build:
	$(CARGO) build --release

test:
	$(CARGO) test

release-test:
	$(CARGO) test --release

fmt:
	$(CARGO) fmt --all

check:
	$(CARGO) build --release 2>&1 | tee /dev/stderr | grep -q "warning:" && exit 1 || true

fuzz:
	$(CARGO) run --release -p glyph-fuzz -- 10000

bench:
	$(CARGO) run --release -p glyph-bench

example:
	$(CARGO) run --release --example export_demo

studio:
	$(CARGO) run --release

loc:
	find crates src tests bench fuzz -name '*.rs' -o -name '*.js' -o -name '*.css' -o -name '*.html' | xargs wc -l | tail -1

clean:
	$(CARGO) clean
