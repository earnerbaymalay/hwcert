use cert_gen::{
    generate_qr_code, verify_certificate, CertError, Certificate, CertificateType, KeyPair,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "hwcert-e2e-diagbox-certgen-{}-{}-{}",
            label,
            std::process::id(),
            id
        ));
        if root.exists() {
            let _ = fs::remove_dir_all(&root);
        }
        fs::create_dir_all(&root).expect("create temp workspace");
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn run_diagbox(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_diagbox"))
        .args(args)
        .output()
        .expect("execute diagbox binary")
}

fn path_arg(path: &Path) -> &str {
    path.to_str().expect("temp path must be valid UTF-8")
}

fn assert_command_ok(out: &std::process::Output, context: &str) {
    assert!(
        out.status.success(),
        "{context} failed (exit={:?}): stdout={}, stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn diagbox_firmware_and_stress_pipeline_integrates_with_cert_gen() {
    let ws = TempWorkspace::new("fw-stress");
    let key_path = ws.path("tech.key");
    let pub_path = ws.path("tech.key.pub");
    let fw_path = ws.path("firmware.json");
    let fw_cert_path = ws.path("firmware-cert.json");
    let stress_path = ws.path("stress.json");
    let stress_cert_path = ws.path("stress-cert.json");

    // 1. Key generation via diagbox must match cert-gen KeyPair contract
    let gen_out = run_diagbox(&[
        "gen-key",
        "-o",
        path_arg(&key_path),
        "--seed",
        "diagbox-certgen-e2e-seed",
    ]);
    assert_command_ok(&gen_out, "diagbox gen-key");

    let key_bytes = fs::read(&key_path).expect("read private key");
    let parsed_kp = KeyPair::from_pkcs8(&key_bytes).expect("cert-gen parses diagbox key");
    let pub_hex = fs::read_to_string(&pub_path)
        .expect("read public key")
        .trim()
        .to_string();
    assert_eq!(parsed_kp.verifying_key_bytes(), pub_hex);

    // 2. Firmware pipeline: diagbox firmware -> diagbox cert -t firmware -> cert-gen + diagbox verify
    let fw_out = run_diagbox(&["firmware", "--check-db", "false", "-o", path_arg(&fw_path)]);
    assert_command_ok(&fw_out, "diagbox firmware");

    let fw_json: Value =
        serde_json::from_str(&fs::read_to_string(&fw_path).expect("read firmware report"))
            .expect("parse firmware JSON");
    assert!(fw_json.get("smbios").is_some());

    let fw_cert_out = run_diagbox(&[
        "cert",
        "-t",
        "firmware",
        "-i",
        path_arg(&fw_path),
        "-k",
        path_arg(&key_path),
        "-o",
        path_arg(&fw_cert_path),
    ]);
    assert_command_ok(&fw_cert_out, "diagbox cert -t firmware");

    let fw_cert: Certificate =
        serde_json::from_str(&fs::read_to_string(&fw_cert_path).expect("read fw cert"))
            .expect("deserialize fw cert into cert_gen::Certificate");
    assert!(matches!(
        fw_cert.cert_type,
        CertificateType::FirmwareVerification
    ));
    assert_eq!(fw_cert.issuer, "HWCert");
    assert_eq!(fw_cert.public_key, pub_hex);
    assert_eq!(fw_cert.payload["data"]["smbios"], fw_json["smbios"]);
    assert_eq!(
        fw_cert.qr_code.as_deref(),
        Some(
            generate_qr_code(&fw_cert.signature)
                .expect("qr for fw sig")
                .as_str()
        )
    );
    assert!(verify_certificate(&fw_cert, &pub_hex).expect("cert-gen verifies fw cert"));

    let fw_verify_out = run_diagbox(&[
        "verify",
        "-i",
        path_arg(&fw_cert_path),
        "-p",
        path_arg(&pub_path),
    ]);
    assert_command_ok(&fw_verify_out, "diagbox verify firmware cert");

    // 3. Stress pipeline: diagbox stress -> diagbox cert -t stress-test -> cert-gen + diagbox verify
    let stress_out = run_diagbox(&[
        "stress",
        "--duration",
        "1",
        "--cooldown",
        "0",
        "--cpu-threads",
        "1",
        "-o",
        path_arg(&stress_path),
    ]);
    assert_command_ok(&stress_out, "diagbox stress");

    let stress_json: Value =
        serde_json::from_str(&fs::read_to_string(&stress_path).expect("read stress report"))
            .expect("parse stress JSON");
    assert_eq!(stress_json["passed"], Value::Bool(true));
    assert!(stress_json["cpu_result"]["ops_per_sec"]
        .as_f64()
        .is_some_and(|ops| ops > 0.0));

    let stress_cert_out = run_diagbox(&[
        "cert",
        "-t",
        "stress-test",
        "-i",
        path_arg(&stress_path),
        "-k",
        path_arg(&key_path),
        "-o",
        path_arg(&stress_cert_path),
    ]);
    assert_command_ok(&stress_cert_out, "diagbox cert -t stress-test");

    let stress_cert: Certificate =
        serde_json::from_str(&fs::read_to_string(&stress_cert_path).expect("read stress cert"))
            .expect("deserialize stress cert into cert_gen::Certificate");
    assert!(matches!(
        stress_cert.cert_type,
        CertificateType::StressTestResult
    ));
    assert_eq!(stress_cert.public_key, pub_hex);
    assert_eq!(
        stress_cert.payload["data"]["cpu_result"],
        stress_json["cpu_result"]
    );
    assert_eq!(
        stress_cert.qr_code.as_deref(),
        Some(
            generate_qr_code(&stress_cert.signature)
                .expect("qr for stress sig")
                .as_str()
        )
    );
    let pdf = stress_cert
        .pdf_data
        .as_ref()
        .expect("stress cert should contain PDF bytes");
    assert!(
        pdf.starts_with(b"%PDF-"),
        "PDF payload must have %PDF- header"
    );
    assert!(verify_certificate(&stress_cert, &pub_hex).expect("cert-gen verifies stress cert"));

    let stress_verify_out = run_diagbox(&[
        "verify",
        "-i",
        path_arg(&stress_cert_path),
        "-p",
        path_arg(&pub_path),
    ]);
    assert_command_ok(&stress_verify_out, "diagbox verify stress cert");

    // 4. Tamper & wrong-key rejection across both cert-gen and diagbox CLI
    let mut tampered = stress_cert.clone();
    tampered.payload["data"]["passed"] = Value::Bool(false);
    assert!(matches!(
        verify_certificate(&tampered, &pub_hex),
        Err(CertError::Verification(_))
    ));

    let tampered_path = ws.path("tampered-stress-cert.json");
    fs::write(
        &tampered_path,
        serde_json::to_string_pretty(&tampered).expect("serialize tampered cert"),
    )
    .expect("write tampered cert");
    let tampered_verify = run_diagbox(&[
        "verify",
        "-i",
        path_arg(&tampered_path),
        "-p",
        path_arg(&pub_path),
    ]);
    assert!(
        !tampered_verify.status.success(),
        "diagbox verify must reject tampered stress cert"
    );

    let wrong_kp = KeyPair::from_seed(&[0x5Au8; 32]);
    assert!(matches!(
        verify_certificate(&stress_cert, &wrong_kp.verifying_key_bytes()),
        Err(CertError::Verification(_))
    ));
}

#[test]
fn diagbox_inventory_cert_matches_cert_gen_schema_and_artifacts() {
    let ws = TempWorkspace::new("inventory-schema");
    let key_path = ws.path("inv.key");
    let pub_path = ws.path("inv.key.pub");
    let inv_path = ws.path("inv.json");
    let cert_path = ws.path("inv-cert.json");

    assert_command_ok(
        &run_diagbox(&["gen-key", "-o", path_arg(&key_path)]),
        "gen-key",
    );
    assert_command_ok(
        &run_diagbox(&["inventory", "-o", path_arg(&inv_path)]),
        "inventory",
    );
    assert_command_ok(
        &run_diagbox(&[
            "cert",
            "-t",
            "hardware",
            "-i",
            path_arg(&inv_path),
            "-k",
            path_arg(&key_path),
            "-o",
            path_arg(&cert_path),
        ]),
        "cert -t hardware",
    );

    let pub_hex = fs::read_to_string(&pub_path)
        .expect("read pubkey")
        .trim()
        .to_string();
    let cert: Certificate =
        serde_json::from_str(&fs::read_to_string(&cert_path).expect("read cert"))
            .expect("deserialize hardware cert");

    assert!(matches!(
        cert.cert_type,
        CertificateType::HardwareAttestation
    ));
    assert_eq!(cert.subject, "Hardware Attestation");
    assert_eq!(cert.public_key, pub_hex);
    assert!(cert.expires_at.is_some());
    assert!(cert
        .pdf_data
        .as_deref()
        .is_some_and(|pdf| pdf.starts_with(b"%PDF-")));
    assert_eq!(
        cert.qr_code.as_deref(),
        Some(
            generate_qr_code(&cert.signature)
                .expect("qr for hardware sig")
                .as_str()
        )
    );
    assert!(verify_certificate(&cert, &pub_hex).expect("cert-gen verifies hardware cert"));
}
