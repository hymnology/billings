.PHONY: help build check test fmt clippy clean deny purity ci songbook docs default

# Default target
default: help

# Display help information
help:
	@echo "Available targets:"
	@echo "  make build           - Build the kernel (cargo check)"
	@echo "  make test            - Run tests"
	@echo "  make check           - Check compilation"
	@echo "  make fmt             - Format code"
	@echo "  make clippy          - Run clippy linter"
	@echo "  make purity          - Assert kernel purity (deny bans + clippy)"
	@echo "  make deny            - Run cargo-deny checks"
	@echo "  make ci              - Run CI checks (strict: RUSTFLAGS=-Dwarnings)"
	@echo "  make clean           - Clean build artifacts"
	@echo "  make songbook        - Open the christmassongbook.net archive in browser"
	@echo "  make help            - Display this help message"
	@echo ""

# Build the kernel
build:
	cargo check --no-default-features --lib

# Run compilation check
check:
	cargo check --no-default-features --lib

# Run tests
test:
	cargo test

# Format code
fmt:
	cargo fmt --all

# Run clippy linter
clippy:
	cargo clippy --all-targets -- -D warnings

# Clean build artifacts
clean:
	cargo clean

# Run cargo-deny bans check
deny:
	cargo deny check bans

# Kernel purity gate: pure build + no banned crates
purity: check deny clippy
	@echo "✓ Purity gate passed"

# CI-strict: warnings are hard errors
ci: export RUSTFLAGS := -Dwarnings
ci: export CARGO_INCREMENTAL := 0
ci: check test clippy purity
	@echo "✓ CI checks passed"

# Open the christmassongbook.net archive in browser
songbook:
	@INDEX="./docs/christmassongbook.net/index.html"; \
	if [ ! -f "$$INDEX" ]; then \
		echo "Error: $$INDEX not found. Run the Wayback download first."; \
		exit 1; \
	fi; \
	if command -v xdg-open >/dev/null 2>&1; then \
		xdg-open "$$INDEX"; \
	elif command -v open >/dev/null 2>&1; then \
		open "$$INDEX"; \
	else \
		echo "No browser opener found. Open $$INDEX manually."; \
		exit 1; \
	fi

