# Critical (臨界) — design a 2D truss bridge, then watch a truck test it. Rust; egui (native and web) and gpui (desktop) editions.
#
#   make run      build and launch the desktop app
#   make run-gpui build and launch the gpui edition
#   make web      build the web bundle into crates/app/dist
#   make check    everything CI gates on; run before push or tag

SHELL   := /bin/bash
OUT     := build
VERSION ?=

export CARGO_PROFILE_RELEASE_LTO        ?= false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS ?= 16

LINT_RUST := 1.100

.DEFAULT_GOAL := help
.PHONY: help setup build run run-gpui test lint fmt check clean release bundle icons web serve site fonts links shots explore

help: ## Show this help
	@grep -E '^[a-zA-Z0-9_-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'

setup: ## Install tools and dependencies
	mise install
	rustup target add wasm32-unknown-unknown
	rustup target add wasm32-unknown-unknown --toolchain $(LINT_RUST)
	git config core.hooksPath .githooks

build: ## Dev build of both desktop editions
	cargo +$(LINT_RUST) build

run: ## Build and launch the desktop app (release codegen, local profile)
	cargo +$(LINT_RUST) run --release -p critical

run-gpui: ## Build and launch the gpui edition (release codegen, local profile)
	cargo +$(LINT_RUST) run --release -p critical-gpui

test: ## Unit and integration tests
	cargo +$(LINT_RUST) test --workspace --no-fail-fast

lint: ## Format and lint checks (run here and in pre-push, not in CI)
	cargo +$(LINT_RUST) fmt --check
	cargo +$(LINT_RUST) clippy --workspace --all-targets -- -D warnings
	cargo +$(LINT_RUST) clippy -p critical --target wasm32-unknown-unknown -- -D warnings
	@git diff --quiet HEAD 2>/dev/null && git rev-parse 'HEAD^{tree}' >"$$(git rev-parse --git-path lint-ok)" || true

fmt: ## Format in place, with the same rustfmt lint checks against
	cargo +$(LINT_RUST) fmt

check: lint test ## Everything CI gates on

clean: ## Remove build output
	cargo clean
	rm -rf $(OUT) crates/app/dist

web: ## Build the web bundle into crates/app/dist
	cd crates/app && trunk build --release

serve: ## Serve the web app with rebuild on change (http://127.0.0.1:8080)
	cd crates/app && trunk serve

site: ## Build the GitHub Pages site into build/site
	cd crates/app && trunk build --release --dist ../../$(OUT)/site --public-url ./

fonts: ## Re-subset the embedded fonts after adding UI text
	/opt/homebrew/bin/bash scripts/subset-fonts.sh </dev/null

links: ## Write share links for every reference design to build/reference-links.txt
	@mkdir -p $(OUT)
	cargo test --release -p critical-core print_reference_links -- --ignored --nocapture 2>/dev/null \
		| sed -n 's/^\([a-z]* #d=.*\)$$/\1/p' >$(OUT)/reference-links.txt
	@wc -l <$(OUT)/reference-links.txt

shots: web links ## Screenshot the web bundle into build/shots (docs/scripts/shot.mjs)
	node docs/scripts/shot.mjs $(OUT)/shots

explore: ## Print reference and best auto-sized costs per site (star thresholds)
	cargo test --release -p critical-core explore_costs -- --ignored --nocapture

release: check ## Tag VERSION=x.y.z and push it; CI builds and publishes the downloads
	@test -n "$(VERSION)" || { echo "VERSION is required: make release VERSION=x.y.z" >&2; exit 2; }
	/opt/homebrew/bin/bash scripts/release.sh "$(VERSION)"

bundle: ## Build target/release/Critical.app and Critical-gpui.app, universal (SIGN_IDENTITY=... to sign)
	/opt/homebrew/bin/bash scripts/bundle-macos.sh </dev/null

icons: ## Regenerate the app icons from packaging/icon.svg and the favicon
	/opt/homebrew/bin/bash scripts/make-icons.sh </dev/null
