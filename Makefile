# Makefile for Jito Restaking Project

# Commands
CARGO := cargo
CARGO_SORT := cargo sort
CARGO_CLIPPY := cargo clippy
CARGO_FMT := cargo +nightly fmt
CARGO_SBF := cargo-build-sbf
CARGO_NEXTEST := cargo nextest
YARN := yarn
SHANK_CLI := ./target/release/shank-cli

# Default target
.PHONY: all
all: build test

# Linting
.PHONY: lint
lint:
	$(CARGO_SORT) --workspace --check
	$(CARGO_FMT) --all --check
	$(CARGO_CLIPPY) --all-features -- -D warnings -D clippy::all -D clippy::nursery -D clippy::integer_division -D clippy::arithmetic_side_effects -D clippy::style -D clippy::perf

# Code generation
.PHONY: generate-code
generate-code: build-release
	$(SHANK_CLI)
	$(YARN) install
	$(YARN) generate-clients
	$(YARN) update-dependencies

# Build debug
.PHONY: build
build:
	$(CARGO) build

# Build release
.PHONY: build-release
build-release:
	$(CARGO) build --release

# Build Solana BPF/SBF programs
.PHONY: build-sbf
build-sbf:
	$(CARGO_SBF) --manifest-path tip-payment-program/Cargo.toml
	$(CARGO_SBF) --manifest-path tip-distribution-program/Cargo.toml

# Run tests
test:
	SBF_OUT_DIR=$(pwd)/target/sbpf-solana-solana/release cargo nextest run --all-features

# Format code
.PHONY: format
format:
	$(CARGO_SORT) --workspace
	$(CARGO_FMT) --all
