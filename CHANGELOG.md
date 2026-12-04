# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

---

## [1.0.0] - 2026-12-04

### Added
- **6-crate diagnostic & signing workspace** (`hw-inventory`, `hw-stress`, `llm-bench`, `fw-check`, `cert-gen`, `diagbox`) plus the `hwcert-tauri` desktop UI (`crates/tauri-app`).
- **Ed25519 certificate generation & verification** (`cert-gen`) with JSON payload signing, QR PNG generation, and one-page PDF certificate export.
- **End-to-end CLI roundtrip & tamper-detection tests** (`crates/diagbox/tests/e2e_cert_roundtrip.rs`) covering `gen-key` (random & deterministic `--seed`), `inventory`, `cert`, `verify`, tampered payload rejection, wrong public key rejection, and optional cross-verification against `hwcert-verifier`.
- **Portable build & prerequisite tooling**: pinned `palexus-shared` git dependencies (`ollama-client`, `palexus-brain-schema`) to commit `dec71ba`, added `scripts/prereqs.mjs` guided prerequisite checker, and added `CODEOWNERS` (#22).

### Changed
- **Relicensed under Apache-2.0** with `NOTICE` and attribution terms (#23).
- **Streamlined CI** across `ubuntu-latest` and `windows-latest` running `cargo clippy --workspace --exclude hwcert-tauri --all-targets` and `cargo test --workspace --exclude hwcert-tauri` (#24).
- Bumped workspace package version and `hwcert-tauri` bundle version to `1.0.0`.

### Fixed
- Fixed `diagbox gen-key` to write matching `<output>.pub` public key files for `verify -p`.
- Fixed `clippy` and `rustfmt` issues across `llm-bench` (`llama_cpp.rs`), `cert-gen`, and `hw-inventory` (`#24`), and suppressed Linux-only `dead_code` warning on `gather_nvidia_gpus` in `crates/hw-inventory/src/gpu.rs` so `ubuntu-latest` CI passes cleanly.

---

## Format

### Types of Changes

- **Added** for new features
- **Changed** for changes in existing functionality
- **Deprecated** for soon-to-be removed features
- **Removed** for now removed features
- **Fixed** for any bug fixes
- **Security** for vulnerability fixes

### Guidelines

- Each version section should have the date: `## [0.1.0] - 2026-11-26`
- Group changes by type
- Use imperative mood: "Add feature" not "Added feature"
- Reference issues/PRs: `Fixes #123`
- Keep entries concise but descriptive
- Link to PRs when possible: `(#456)`

### Release Process

1. Update `CHANGELOG.md` with release notes
2. Update version in `Cargo.toml` and `package.json`
3. Commit: `chore(release): v0.1.0`
4. Tag: `git tag v0.1.0`
5. Push: `git push origin main --tags`
6. GitHub Actions creates release automatically

---

*This changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).*