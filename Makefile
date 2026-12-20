.PHONY: build test fmt lint clean bindings wasm-hash hash

build:
	stellar contract build

test:
	cargo test

fmt:
	cargo fmt --all
	cd fuzz && cargo fmt --all

lint:
	cargo clippy --all-targets -- -D warnings
	cd fuzz && cargo clippy --all-targets -- -D warnings

clean:
	cargo clean

wasm-hash:
	./scripts/wasm-hash.sh

hash:
	sha256sum target/wasm32v1-none/release/aidline.wasm

bindings: build
	stellar contract bindings typescript --wasm target/wasm32v1-none/release/aidline.wasm --output-dir packages/aidline-bindings --overwrite
