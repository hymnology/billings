.PHONY: help build check test fmt clippy clean deny purity ci songbook docs default \
	ayce actionlint build_test nextest test-kernel check-features check-purity no-free-fns render-corpus create_docs text render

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
	@echo "  make ayce            - All You Can Eat: every check at CI strictness"
	@echo "  make nextest         - Run the full-featured suite with cargo-nextest"
	@echo "  make test-kernel     - Kernel tests: pure build, then --features full"
	@echo "  make check-features  - Check the kernel with each feature alone"
	@echo "  make check-purity    - Assert no banned crate in the pure dependency tree"
	@echo "  make no-free-fns     - Assert no module-level functions (EPIC-13 guard)"
	@echo "  make render-corpus   - Render the seed corpus through LilyPond"
	@echo "  make text HYMN       - Print a hymn's words, e.g. make text the-first-nowell"
	@echo "  make render HYMN     - Make its PDF, SVG, PNG and MIDI, e.g. make render auld-lang-syne"
	@echo "  make actionlint      - Lint GitHub Actions workflows"
	@echo "  make docs            - Build and open rustdoc"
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
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --workspace --all-targets $(FULL) -- -D warnings

# Clean build artifacts
clean:
	cargo clean

# Run cargo-deny bans check
deny:
	cargo deny check bans

# Kernel purity gate: pure build + no banned crates
purity: check deny clippy no-free-fns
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

# ---------------------------------------------------------------------------
# ayce and its prerequisites (mirrors ImperialBower/pkcore's `make ayce`).
# ---------------------------------------------------------------------------

# Dev targets build and test the workspace with the kernel's `full` umbrella
# feature (the codec). test-kernel, check-features and check-purity cover the
# lean builds.
FULL := --features hymn-kernel/full

# Pipe-separated crate names that must be ABSENT from the pure dependency tree.
# Keep in sync with deny.toml and .github/workflows/kernel-purity.yml.
BANNED := serde_yaml|serde_yaml_ng|serde_yaml_bw|roxmltree|tokio|reqwest|hyper|tonic|axum|rusqlite|sqlx

# Kernel features checked one at a time by check-features.
KERNEL_FEATURES := serde codec-yaml import-musicxml full

# Run tests with cargo-nextest (offers to install it if missing)
nextest:
	@if ! cargo nextest --version >/dev/null 2>&1; then \
		echo "cargo-nextest is not installed."; \
		printf "Would you like to install it now? [y/N] "; \
		read answer; \
		if [ "$$answer" = "y" ] || [ "$$answer" = "Y" ]; then \
			cargo install --locked cargo-nextest; \
		else \
			echo "Skipping. Run 'cargo install cargo-nextest' to install manually."; \
			exit 1; \
		fi; \
	fi
	cargo nextest run --workspace $(FULL)

# Clean once, then build, run nextest, and run doc tests
build_test: clean
	cargo build --workspace $(FULL)
	$(MAKE) nextest
	cargo test --doc --workspace $(FULL)

# Mirror the CI `lints` job's tests: `default = []` means plain `cargo test`
# never touches the codec, so the pure build and the full build are each run.
test-kernel:
	cargo test -p hymn-kernel --no-default-features
	cargo test -p hymn-kernel --features full

# Each kernel feature must compile alone, lib and tests.
check-features:
	@cargo check -p hymn-kernel --no-default-features --lib --tests || exit 1; \
	for f in $(KERNEL_FEATURES); do \
		echo "--- cargo check -p hymn-kernel --no-default-features --features $$f --lib --tests"; \
		cargo check -p hymn-kernel --no-default-features --features $$f --lib --tests || exit 1; \
	done

# Mirror the CI `purity` job: no banned (I/O / format / transport) crate in the
# pure tree, plus cargo-deny's bans check.
check-purity:
	@if cargo tree -p hymn-kernel --no-default-features --edges normal --prefix none \
	     | sort -u | grep -E "^($(BANNED)) "; then \
		echo "ERROR: banned crate present in the pure (no-default-features) build"; \
		exit 1; \
	fi
	@echo "✓ pure kernel dependency tree is clean"
	cargo deny check bans

# EPIC-13 convention guard: every function hangs off a type. Runs the guard's
# own tests, then the guard in --strict mode (test helpers count too).
GUARD_DIR := .claude/skills/domain-kernel/scripts
no-free-fns:
	python3 -m unittest discover -s $(GUARD_DIR) -p 'test_check_no_free_fns.py'
	python3 $(GUARD_DIR)/check_no_free_fns.py --strict crates/hymn-kernel crates/hymn-render crates/hymn-ingest

# Mirror the CI `render-integration` job's end-to-end proof. Missing lilypond =
# skip with a warning so ayce works without it; a real failure still fails.
render-corpus:
	@if command -v lilypond >/dev/null 2>&1; then \
		cargo run -p hymn-render --example render_corpus; \
	else \
		echo "WARNING: lilypond not installed — skipping corpus render. Install with 'brew install lilypond'."; \
	fi

# Print the words of one hymn: `make text the-first-nowell`. The name is a file
# in corpus/texts/ without `.yaml`; with no name, or a wrong one, it lists them.
# make reads the name as a second target, so give that target nothing to do.
ifneq (,$(filter text render,$(firstword $(MAKECMDGOALS))))
HYMN := $(wordlist 2,$(words $(MAKECMDGOALS)),$(MAKECMDGOALS))
ifneq (,$(HYMN))
.PHONY: $(HYMN)
$(eval $(HYMN):;@:)
endif
endif
text:
	@cargo run -q -p hymn-render --example print_text -- "$(HYMN)"

# Make every format of one hymn in corpus-render/: `make render auld-lang-syne`.
# The name is a file in corpus/pairings/ without `.yaml`; with no name, or a
# wrong one, it lists them.
render:
	@cargo run -q -p hymn-render --example render_pairing -- "$(HYMN)" --all-formats

# Lint GitHub Actions workflow files (auto-discovers .github/workflows/).
# Install with `brew install actionlint`. Missing tool = skip with a warning.
actionlint:
	@if command -v actionlint >/dev/null 2>&1; then \
		actionlint; \
	else \
		echo "WARNING: actionlint not installed — skipping workflow lint. Please install it: https://github.com/rhysd/actionlint#installation"; \
	fi

# Build rustdoc for the workspace
create_docs:
	cargo doc --no-deps --workspace $(FULL)

# Open documentation in browser
docs: create_docs
	@DOC_PATH="./target/doc/hymn_kernel/index.html"; \
	if command -v xdg-open >/dev/null 2>&1; then \
		xdg-open "$$DOC_PATH"; \
	elif command -v open >/dev/null 2>&1; then \
		open "$$DOC_PATH"; \
	else \
		echo "Open $$DOC_PATH manually."; \
		exit 1; \
	fi

# All You Can Eat - Run all checks at CI strictness.
# Target-specific exports propagate to every prerequisite recipe, so warnings
# become hard errors exactly like the GitHub Actions jobs. Standalone targets
# (e.g. `make test`) stay lenient.
ayce: export RUSTFLAGS := -Dwarnings
ayce: export CARGO_INCREMENTAL := 0
ayce: fmt actionlint build_test test-kernel check-features check-purity no-free-fns clippy render-corpus create_docs
	@echo "✓ ayce: all checks passed"
