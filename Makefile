# chase CLI — task runner: build/test/lint/fmt/clean/install, a cheap `smoke`
# check, and an aggregate `verify` gate. Thin wrappers over cargo so a green
# local run predicts a green CI run.

BIN := chse
CARGO := cargo

.PHONY: all build release test lint fmt fmt-check clean install deps smoke verify dev

all: verify

build: SIGN_TARGET = target/debug/$(BIN)
build:
	$(CARGO) build
	@$(SIGN)

release: SIGN_TARGET = target/release/$(BIN)
release:
	$(CARGO) build --release
	@$(SIGN)

test:
	$(CARGO) test --all

lint:
	$(CARGO) clippy --all-targets -- -D warnings

fmt:
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all -- --check

clean:
	$(CARGO) clean

# `cargo install` ad-hoc signs, which gives the binary a *new* code identity
# every time. macOS scopes keychain "Always Allow" grants to that identity, so
# an unsigned reinstall silently revokes them and the next run prompts again.
# The one secret this CLI can store is the bearer token of `mcp --http`, which is
# why it is signed on the same terms as the rest of the family.
install: SIGN_TARGET = $${CARGO_INSTALL_ROOT:-$$HOME/.cargo}/bin/$(BIN)
install:
	$(CARGO) install --path . --force --locked
	@$(SIGN)

deps:
	$(CARGO) fetch

# Cheap sanity checks needing no network or credential. Every run has its own
# HOME and XDG_CONFIG_HOME in a temporary directory, and CHSE_INBOX removed, so
# smoke never reads the real config or inbox. chse has no test-only variable or
# feature: that home is the whole isolation. The import runs are the point: they
# prove the release binary parses a Chase export, not merely that it starts.
# Each exit code is checked exactly. The profile is removed at the end; the
# scratch directory stays for the OS to clear.
smoke: release
	@set -e; d=$$(mktemp -d); \
	chse() { env -u CHSE_INBOX HOME="$$d" USERPROFILE="$$d" XDG_CONFIG_HOME="$$d/.config" \
		./target/release/$(BIN) "$$@"; }; \
	expect() { want=$$1; shift; code=0; chse "$$@" >/dev/null 2>&1 || code=$$?; \
		test $$code -eq $$want || { echo "smoke: chse $$* exited $$code, not $$want"; exit 1; }; }; \
	chse --version >/dev/null; chse --help >/dev/null; chse info >/dev/null; \
	chse auth status >/dev/null; chse mcp --list-tools >/dev/null; chse --json profiles list >/dev/null; \
	chse --json -q import csv tests/fixtures/card-modern.csv >/dev/null; \
	chse --json -q import scan tests/fixtures >/dev/null; \
	expect 2 --json import scan; \
	expect 2 --json mcp </dev/null; \
	expect 2 --json config set inbox "$$PWD/tests/fixtures"; \
	chse -q profiles add smoke; \
	expect 2 --json import scan; \
	chse config set inbox "$$PWD/tests/fixtures" --profile smoke; \
	chse --json -q import scan --profile smoke >/dev/null; \
	chse --json -q import csv tests/fixtures/card-modern.csv --profile smoke >/dev/null; \
	expect 2 --json import csv tests/fixtures/card-modern.csv --profile nobody; \
	code=0; CHSE_INBOX=/nonexistent HOME="$$d" XDG_CONFIG_HOME="$$d/.config" \
		./target/release/$(BIN) mcp --profile smoke </dev/null >/dev/null 2>&1 || code=$$?; \
	test $$code -eq 2 || { echo "smoke: CHSE_INBOX was not refused (exit $$code)"; exit 1; }; \
	chse -q profiles remove smoke --force; \
	test -f tests/fixtures/card-modern.csv || { echo "smoke: a removal touched the inbox"; exit 1; }; \
	for c in import "import csv" "import scan" "import inspect" auth "auth status" config "config path" \
		"config show" "config set" "config unset" profiles "profiles list" "profiles add" "profiles rename" \
		"profiles remove" "profiles adopt" "profiles leftovers" mcp self-update completions info; do \
		chse $$c --help >/dev/null || exit 1; done
	@echo "smoke ok"

verify: fmt-check lint test smoke

# Debug build re-signed with the same stable pk-cli-codesign identity, so the
# dev loop doesn't re-prompt either (see cli-common/scripts).
dev: SIGN_TARGET = target/debug/$(BIN)
dev:
	cargo build
	@$(SIGN)

# Shared re-signing step. No-ops with a note when the helper or identity is
# absent (CI, Linux, a fresh machine that hasn't run setup-dev-signing.sh).
define SIGN
if [ -x "$$HOME/Dev/cli-common/scripts/dev-sign.sh" ]; then \
	"$$HOME/Dev/cli-common/scripts/dev-sign.sh" "$(SIGN_TARGET)"; \
else echo "cli-common/scripts/dev-sign.sh not found — $(SIGN_TARGET) left ad-hoc signed"; fi
endef
