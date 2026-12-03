# HWCert

Offline hardware diagnostics for IT techs: inventory a machine, stress it, benchmark a local LLM on it, check firmware, then issue an Ed25519-signed certificate (JSON + QR + PDF) that anyone can verify at [earnerbaymalay.github.io/hwcert-verifier](https://earnerbaymalay.github.io/hwcert-verifier/).

## Prerequisites

| Tool | Version | Needed for |
| --- | --- | --- |
| Rust (cargo) | 1.75+ | building the crates |
| Git | any | clone / dependencies |

Run `node scripts/prereqs.mjs` for a guided check (needs Node.js 18+): it reports what is missing, shows the exact install command for your OS and asks before running it (`--check` report-only, `--yes` accept all). No sibling repositories or specific folder layout are required.

## Crates

| Crate | What it does | Status |
|-------|--------------|--------|
| `hw-inventory` | CPU, memory, storage, system, battery via `sysinfo`; NVIDIA GPUs via NVML (`--features nvml`) | USB/PCI enumeration and SMART data are stubs |
| `hw-stress` | CPU, memory and disk stress with a thermal log | GPU stress is a placeholder (`--features gpu`); temperature sensors not read yet |
| `llm-bench` | LLM benchmark: tok/s, TTFT, TPOT, latency percentiles | **Ollama** backend works; candle / llama.cpp / ONNX are stubs |
| `fw-check` | SMBIOS info + firmware update database lookup | Update DB not published yet; use `--check-db false` offline |
| `cert-gen` | Ed25519 signing/verification, QR PNG, one-page PDF | Done |
| `diagbox` | CLI over all of the above | Done |
| `tauri-app` | Desktop UI over all of the above | Done (basic) |

## Quick start

```bash
cargo run -p diagbox -- inventory -o inv.json
cargo run -p diagbox -- stress --help
cargo run -p diagbox -- bench --runs 5                     # Ollama, default model from palexus-brain
cargo run -p diagbox -- bench -m qwen3.5:2b --runs 5 -o bench.json
cargo run -p diagbox -- firmware --check-db false
cargo run -p diagbox -- gen-key -o key
cargo run -p diagbox -- cert -t hardware -i inv.json -k key -o cert.json
cargo run -p diagbox -- verify -i cert.json -p key.pub
cargo run -p hwcert-tauri                                  # desktop app
```

`bench` needs a running Ollama (`ollama serve`). The endpoint and default model come from the shared **palexus-brain** config (`palexus-brain config show`), e.g. `PALEXUS_BRAIN_INFERENCE__DEFAULT_MODEL=qwen3.5:2b`.

## Build

Rust stable. This repo builds inside the `ai-cli-work` workspace: it depends on `../shared/ollama-client` and `../shared/palexus-brain-schema`.

```bash
cargo build --workspace
cargo test --workspace
```

Optional features: `nvml` (hw-inventory), `gpu` (hw-stress), `llama` / `onnx` (llm-bench, diagbox, tauri-app; need extra native toolchains).

## License

Licensed under the [Apache License 2.0](LICENSE). You may use, modify and redistribute this project, including commercially, provided you keep the copyright notice and the [NOTICE](NOTICE) file, credit the original project and author (earnerbaymalay), and state any changes you made. The name "HWCert" and related branding are not licensed for use as the name of a derivative product.

If you build on HWCert, please link to https://github.com/earnerbaymalay/hwcert in your README or credits screen.

