# Glyph development tasks. No external build system, no network at runtime.
CARGO ?= cargo
NPM ?= npm

.PHONY: all build test release-test fmt check fuzz bench example studio playwright verify clean loc

all: build test

build:
	$(CARGO) build --release

test:
	$(CARGO) test --workspace

release-test:
	$(CARGO) test --workspace --release

fmt:
	$(CARGO) fmt --all

check:
	$(CARGO) build --release
	$(CARGO) test --workspace --release

fuzz:
	$(CARGO) run --release -p glyph-fuzz -- --iterations 10000

bench:
	$(CARGO) run --release -p glyph-bench

example:
	$(CARGO) run --release --example export_demo

studio:
	$(CARGO) run --release

playwright:
	$(NPM) run test:studio

verify: check playwright

loc:
	find crates src tests bench fuzz examples -type f \( -name '*.rs' -o -name '*.js' -o -name '*.css' -o -name '*.html' \) | xargs wc -l | tail -1

clean:
	$(CARGO) clean
