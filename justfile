set shell := ["bash", "-uc"]

# Show available recipes
default:
    @just --list

# Run the monitor
[group('run')]
[positional-arguments]
run *args:
    cargo run -- "$@"

# Record doc/demo.gif from demo.tape, in a container that shows nothing of this machine
[group('run')]
demo:
    docker build -f demo/Dockerfile -t lazymon-demo .
    vhs demo.tape

# Lint with warnings as errors
[group('dev')]
lint:
    cargo clippy --locked --all-targets -- -D warnings

# Format the workspace in place
[group('dev')]
fmt:
    cargo fmt --all

# Run the full test suite
[group('dev')]
test:
    cargo test --locked --all-targets

cargo_deny := "0.20.2"

# Install the tools the gate needs beyond the Rust toolchain
[group('dev')]
tools:
    cargo install --locked cargo-deny@{{ cargo_deny }}

# Check advisories, licences, duplicate crates and sources against deny.toml
[group('dev')]
deny:
    cargo deny --locked check

# `cargo fmt --check` belongs to no other recipe: `fmt` rewrites files,
# which is the opposite of what a gate should do.

# Run the whole quality gate
[group('dev')]
check: lint test deny
    cargo fmt --all -- --check

# Build the release binary, sign it ad hoc, and copy it to dist/
[group('deploy')]
build:
    cargo build --locked --release
    mkdir -p dist
    cp target/release/lazymon dist/
    codesign --force --sign - dist/lazymon

# Install the dist binary to ~/self-made-bin/ as a new file, because macOS kills a binary rewritten in place
[group('deploy')]
ship: build
    cp dist/lazymon ~/self-made-bin/lazymon.new
    mv -f ~/self-made-bin/lazymon.new ~/self-made-bin/lazymon
