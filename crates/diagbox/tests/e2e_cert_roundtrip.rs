use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hwcert-diagbox-e2e-{}-{}-{}",
            label,
            std::process::id(),
            id
        ));
        if path.exists() {
            let _ = fs::remove_dir_all(&path);
        }
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn diagbox_bin() -> &'static str {
    env!("CARGO_BIN_EXE_diagbox")
}

fn run_diagbox(args: &[&str]) -> std::process::Output {
    Command::new(diagbox_bin())
        .args(args)
        .output()
        .expect("failed to execute diagbox binary")
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("temp path must be valid UTF-8")
}

#[test]
fn diagbox_hardware_cert_roundtrip_and_tamper_detection() {
    let dir = TempDir::new("hardware");
    let key_path = dir.join("tech.key");
    let pub_path = dir.join("tech.key.pub");
    let inv_path = dir.join("inventory.json");
    let cert_path = dir.join("hardware-cert.json");

    // 1. Generate Ed25519 key pair
    let gen_out = run_diagbox(&["gen-key", "-o", path_str(&key_path)]);
    assert!(
        gen_out.status.success(),
        "gen-key failed: {}",
        String::from_utf8_lossy(&gen_out.stderr)
    );
    assert!(key_path.exists(), "private key file must exist");
    assert!(pub_path.exists(), "public key file must exist");

    let pub_hex = fs::read_to_string(&pub_path)
        .expect("read pubkey")
        .trim()
        .to_string();
    assert_eq!(pub_hex.len(), 64, "Ed25519 public key must be 32-byte hex");

    // 2. Gather hardware inventory from this machine
    let inv_out = run_diagbox(&["inventory", "-o", path_str(&inv_path)]);
    assert!(
        inv_out.status.success(),
        "inventory failed: {}",
        String::from_utf8_lossy(&inv_out.stderr)
    );
    let inv_raw = fs::read_to_string(&inv_path).expect("read inventory");
    let inv_json: Value = serde_json::from_str(&inv_raw).expect("valid inventory JSON");
    assert!(
        inv_json.get("cpu").is_some(),
        "inventory JSON should contain cpu section"
    );

    // 3. Sign hardware attestation certificate (with QR + PDF)
    let cert_out = run_diagbox(&[
        "cert",
        "-t",
        "hardware",
        "-i",
        path_str(&inv_path),
        "-k",
        path_str(&key_path),
        "-o",
        path_str(&cert_path),
    ]);
    assert!(
        cert_out.status.success(),
        "cert generation failed: {}",
        String::from_utf8_lossy(&cert_out.stderr)
    );

    let cert_raw = fs::read_to_string(&cert_path).expect("read cert");
    let cert_json: Value = serde_json::from_str(&cert_raw).expect("valid cert JSON");
    assert_eq!(cert_json["cert_type"], "HardwareAttestation");
    assert_eq!(cert_json["public_key"], pub_hex);
    assert!(cert_json["qr_code"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(cert_json["pdf_data"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));

    // 4. Verify valid certificate succeeds
    let verify_ok = run_diagbox(&[
        "verify",
        "-i",
        path_str(&cert_path),
        "-p",
        path_str(&pub_path),
    ]);
    assert!(
        verify_ok.status.success(),
        "valid cert should verify: stdout={}, stderr={}",
        String::from_utf8_lossy(&verify_ok.stdout),
        String::from_utf8_lossy(&verify_ok.stderr)
    );

    // 5. Tamper with a payload field (CPU brand) -> verification must fail
    let mut tampered = cert_json.clone();
    tampered["payload"]["hardware_inventory"]["cpu"]["brand"] =
        Value::String("TAMPERED-CPU-BRAND".to_string());
    let tampered_path = dir.join("tampered-cert.json");
    fs::write(
        &tampered_path,
        serde_json::to_string_pretty(&tampered).expect("serialize tampered"),
    )
    .expect("write tampered cert");

    let verify_tampered = run_diagbox(&[
        "verify",
        "-i",
        path_str(&tampered_path),
        "-p",
        path_str(&pub_path),
    ]);
    assert!(
        !verify_tampered.status.success(),
        "tampered certificate must be rejected"
    );

    // 6. Verify with a different public key -> verification must fail
    let other_key = dir.join("other.key");
    let other_pub = dir.join("other.key.pub");
    let other_gen = run_diagbox(&["gen-key", "-o", path_str(&other_key)]);
    assert!(other_gen.status.success(), "second gen-key failed");

    let verify_wrong_key = run_diagbox(&[
        "verify",
        "-i",
        path_str(&cert_path),
        "-p",
        path_str(&other_pub),
    ]);
    assert!(
        !verify_wrong_key.status.success(),
        "certificate verified with wrong public key must be rejected"
    );

    // 7. If sibling hwcert-verifier repo and node are available, cross-verify via WebCrypto JS verifier
    if let Some(verifier_script) = find_sibling_verifier_script() {
        let node_out = Command::new("node")
            .arg(&verifier_script)
            .args(["--cert", path_str(&cert_path), "--pub", path_str(&pub_path)])
            .output();
        if let Ok(output) = node_out {
            assert!(
                output.status.success(),
                "hwcert-verifier rejected fresh diagbox cert: stdout={}, stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

fn find_sibling_verifier_script() -> Option<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for ancestor in manifest_dir.ancestors().skip(2).take(4) {
        let candidate = ancestor
            .join("hwcert-verifier")
            .join("scripts")
            .join("test-verifier.mjs");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[test]
fn diagbox_deterministic_seed_and_optional_artifacts() {
    let dir = TempDir::new("seed-flags");
    let key1 = dir.join("seed1.key");
    let key2 = dir.join("seed2.key");

    let out1 = run_diagbox(&[
        "gen-key",
        "-o",
        path_str(&key1),
        "--seed",
        "hwcert-deterministic-test-seed",
    ]);
    let out2 = run_diagbox(&[
        "gen-key",
        "-o",
        path_str(&key2),
        "--seed",
        "hwcert-deterministic-test-seed",
    ]);
    assert!(out1.status.success() && out2.status.success());

    let pub1 = fs::read_to_string(dir.join("seed1.key.pub")).expect("read pub1");
    let pub2 = fs::read_to_string(dir.join("seed2.key.pub")).expect("read pub2");
    assert_eq!(
        pub1.trim(),
        pub2.trim(),
        "same seed must derive identical key"
    );

    // Test firmware and stress-test certs with --qr false --pdf false
    let sample_input = dir.join("sample.json");
    fs::write(
        &sample_input,
        r#"{"device":"nvme0","status":"ok","score":99.5}"#,
    )
    .expect("write sample input");

    for (cert_type, expected_variant) in [
        ("firmware", "FirmwareVerification"),
        ("stress-test", "StressTestResult"),
    ] {
        let cert_path = dir.join(&format!("{cert_type}-cert.json"));
        let cert_out = run_diagbox(&[
            "cert",
            "-t",
            cert_type,
            "-i",
            path_str(&sample_input),
            "-k",
            path_str(&key1),
            "-o",
            path_str(&cert_path),
            "--qr",
            "false",
            "--pdf",
            "false",
        ]);
        assert!(
            cert_out.status.success(),
            "cert -t {cert_type} failed: {}",
            String::from_utf8_lossy(&cert_out.stderr)
        );

        let cert_json: Value =
            serde_json::from_str(&fs::read_to_string(&cert_path).expect("read cert"))
                .expect("parse cert");
        assert_eq!(cert_json["cert_type"], expected_variant);
        assert!(cert_json["qr_code"].is_null());
        assert!(cert_json["pdf_data"].is_null());

        let verify_out = run_diagbox(&[
            "verify",
            "-i",
            path_str(&cert_path),
            "-p",
            path_str(&dir.join("seed1.key.pub")),
        ]);
        assert!(
            verify_out.status.success(),
            "verify for {cert_type} cert failed"
        );
    }
}
