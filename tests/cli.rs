//! Integration tests for the `caia` binary (`check` and `list`) over `tempfile` fixtures.
//!
//! The repository's own `accounts/` directory is read for one test; its vendor fixture is built
//! from the shipped files' `vendor`/`enabled_access`/`models_allow` values read in the test, so
//! no vendor files are copied into this repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use caia::load_accounts;

fn caia(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caia"))
        .args(args)
        .output()
        .expect("run caia binary")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn accounts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("accounts")
}

fn quoted(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| format!("\"{value}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn write_account(dir: &Path, name: &str, vendor: &str, access: &[&str], pools: &str) {
    let text = format!(
        "title = \"{name} title\"\nvendor = \"{vendor}\"\nform = \"free\"\nzones = [\"public\"]\nserves = [\"ada@git.example.org\"]\nenabled_access = [{}]\n{pools}",
        quoted(access)
    );
    std::fs::write(dir.join(format!("{name}.toml")), text).unwrap();
}

fn pool(id: &str) -> String {
    format!("[[pools]]\nid = \"{id}\"\n")
}

fn write_vendor(dir: &Path, vendor: &str, access: &[&str], models: &[&str]) {
    let mut text = format!("title = \"{vendor} title\"\n");
    for id in access {
        text.push_str(&format!(
            "\n[[access]]\nid = \"{id}\"\nharness = \"h\"\npath = \"h\"\ntimeout_secs = 60\nargv = [\"true\"]\n"
        ));
    }
    for id in models {
        text.push_str(&format!("\n[[models]]\nid = \"{id}\"\nmaker = \"mk\"\n"));
    }
    std::fs::write(dir.join(format!("{vendor}.toml")), text).unwrap();
}

fn two_account_fixture() -> (tempfile::TempDir, tempfile::TempDir) {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    // Write beta first so creation order differs from sort order.
    let beta = format!(
        "title = \"Beta title\"\nvendor = \"vend\"\nform = \"subscription\"\nzones = [\"private\"]\nenabled_access = [\"acc1\"]\nmodels_allow = []\nreview_only = true\nserves = [\"ada@git.example.org\"]\n{}",
        pool("beta/p")
    );
    std::fs::write(accounts.path().join("beta.toml"), beta).unwrap();
    let alpha = format!(
        "title = \"Alpha title\"\nvendor = \"vend\"\nform = \"free\"\nzones = [\"public\", \"confidential\"]\nenabled_access = [\"acc1\"]\nmodels_allow = [\"m1\"]\nserves = [\"git.example.org/acme\"]\n{}",
        pool("alpha/p")
    );
    std::fs::write(accounts.path().join("alpha.toml"), alpha).unwrap();
    (accounts, vendors)
}

#[test]
fn list_prints_rows_sorted_by_name() {
    let (accounts, _vendors) = two_account_fixture();
    let output = caia(&["list", "--accounts", accounts.path().to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let out = stdout(&output);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert_eq!(lines[0], "name vendor form zones pools enabled_access");
    assert!(lines[1].starts_with("alpha vend free "), "{out}");
    assert!(lines[1].contains("public,confidential"), "{out}");
    assert!(lines[1].contains("alpha/p"), "{out}");
    assert!(lines[2].starts_with("beta vend subscription "), "{out}");
    assert!(lines[2].contains("beta/p"), "{out}");
}

#[test]
fn list_json_has_expected_keys_and_values() {
    let (accounts, _vendors) = two_account_fixture();
    let output = caia(&[
        "list",
        "--accounts",
        accounts.path().to_str().unwrap(),
        "--json",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let rows = value.as_array().expect("JSON array");
    assert_eq!(rows.len(), 2);
    let alpha = &rows[0];
    assert_eq!(alpha["name"], "alpha");
    assert_eq!(alpha["title"], "Alpha title");
    assert_eq!(alpha["vendor"], "vend");
    assert_eq!(alpha["form"], "free");
    assert_eq!(
        alpha["zones"],
        serde_json::json!(["public", "confidential"])
    );
    assert_eq!(alpha["pools"], serde_json::json!(["alpha/p"]));
    assert_eq!(alpha["enabled_access"], serde_json::json!(["acc1"]));
    assert_eq!(alpha["review_only"], false);
    let beta = &rows[1];
    assert_eq!(beta["name"], "beta");
    assert_eq!(beta["review_only"], true);
}

#[test]
fn list_on_empty_directory_prints_only_header() {
    let dir = tempfile::tempdir().unwrap();
    let output = caia(&["list", "--accounts", dir.path().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "name vendor form zones pools enabled_access\n"
    );

    let output = caia(&["list", "--accounts", dir.path().to_str().unwrap(), "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value.as_array().map(Vec::len), Some(0));
}

#[test]
fn check_passes_on_matching_fixture() {
    let (accounts, vendors) = two_account_fixture();
    let output = caia(&[
        "check",
        "--accounts",
        accounts.path().to_str().unwrap(),
        "--vendors",
        vendors.path().to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
}

#[test]
fn check_passes_on_shipped_accounts_with_fixture_vendors() {
    let vendors = tempfile::tempdir().unwrap();
    let mut by_vendor: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for account in load_accounts(&accounts_dir()).unwrap().values() {
        let entry = by_vendor.entry(account.vendor.clone()).or_default();
        entry.0.extend(account.enabled_access.iter().cloned());
        entry.1.extend(account.models_allow.iter().cloned());
    }
    for (vendor, (access, models)) in &by_vendor {
        let access: Vec<&str> = access.iter().map(String::as_str).collect();
        let models: Vec<&str> = models.iter().map(String::as_str).collect();
        write_vendor(vendors.path(), vendor, &access, &models);
    }
    // The shipped vendors are exactly the ones the accounts declare.
    assert_eq!(
        by_vendor.keys().cloned().collect::<Vec<_>>(),
        [
            "anthropic",
            "freellmapi",
            "google",
            "google-gateway",
            "local",
            "openai",
            "opencode-go",
        ]
    );
    let output = caia(&[
        "check",
        "--accounts",
        accounts_dir().to_str().unwrap(),
        "--vendors",
        vendors.path().to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
}

#[test]
fn check_without_vendors_skips_cross_checks_with_note() {
    let (accounts, _vendors) = two_account_fixture();
    let output = caia(&["check", "--accounts", accounts.path().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("vendor cross-checks skipped"),
        "{}",
        stderr(&output)
    );
}

fn check_fails(accounts_dir: &Path, vendors_dir: &Path) -> Output {
    caia(&[
        "check",
        "--accounts",
        accounts_dir.to_str().unwrap(),
        "--vendors",
        vendors_dir.to_str().unwrap(),
    ])
}

fn check_json(accounts_dir: &Path, vendors_dir: &Path) -> Output {
    caia(&[
        "check",
        "--accounts",
        accounts_dir.to_str().unwrap(),
        "--vendors",
        vendors_dir.to_str().unwrap(),
        "--json",
    ])
}

#[test]
fn check_fails_for_unknown_vendor() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    write_account(
        accounts.path(),
        "alpha",
        "nope",
        &["acc1"],
        &pool("alpha/p"),
    );
    let output = check_fails(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "account alpha: unknown vendor \"nope\"\n");

    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "");
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "accounts": 1,
            "errors": ["account alpha: unknown vendor \"nope\""],
        })
    );
}

#[test]
fn check_fails_for_unknown_access() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    write_account(
        accounts.path(),
        "alpha",
        "vend",
        &["missing"],
        &pool("alpha/p"),
    );
    let output = check_fails(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "account alpha: enabled_access \"missing\" not declared on vendor vend\n"
    );

    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "");
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "accounts": 1,
            "errors": ["account alpha: enabled_access \"missing\" not declared on vendor vend"],
        })
    );
}

#[test]
fn check_fails_for_duplicate_pool_id_across_files() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    write_account(accounts.path(), "alpha", "vend", &[], &pool("dup/p"));
    write_account(accounts.path(), "beta", "vend", &[], &pool("dup/p"));
    let output = check_fails(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "duplicate pool id \"dup/p\" across accounts\n"
    );

    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "");
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "accounts": 2,
            "errors": ["duplicate pool id \"dup/p\" across accounts"],
        })
    );
}

#[test]
fn check_collects_multiple_violations_across_accounts() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    // Write beta first so file creation order differs from BTreeMap order.
    write_account(accounts.path(), "beta", "vend", &["acc1"], &pool("dup/p"));
    write_account(
        accounts.path(),
        "alpha",
        "vend",
        &["missing"],
        &pool("dup/p"),
    );

    let output = check_fails(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output).lines().collect::<Vec<_>>(),
        vec![
            "account alpha: enabled_access \"missing\" not declared on vendor vend",
            "duplicate pool id \"dup/p\" across accounts",
        ]
    );

    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "");
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "accounts": 2,
            "errors": [
                "account alpha: enabled_access \"missing\" not declared on vendor vend",
                "duplicate pool id \"dup/p\" across accounts",
            ],
        })
    );
}

#[test]
fn check_fails_for_zero_max_age() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    write_account(
        accounts.path(),
        "alpha",
        "vend",
        &[],
        "[[pools]]\nid = \"alpha/p\"\nmax_age_secs = 0\n",
    );
    let output = check_fails(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("account alpha"), "{err}");
    assert!(err.contains("max_age_secs = 0"), "{err}");

    // The vendor-independent rule also fires without --vendors.
    let output = caia(&["check", "--accounts", accounts.path().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("max_age_secs = 0"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn check_json_on_failing_fixture_has_errors_array() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "vend", &["acc1"], &["m1"]);
    write_account(accounts.path(), "alpha", "nope", &[], &pool("alpha/p"));
    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["accounts"], 1);
    let errors = value["errors"].as_array().expect("errors array");
    assert_eq!(
        errors,
        &vec![serde_json::json!("account alpha: unknown vendor \"nope\"")]
    );
}

#[test]
fn help_works_and_unknown_flags_exit_2() {
    for sub in ["check", "list"] {
        let output = caia(&[sub, "--help"]);
        assert_eq!(output.status.code(), Some(0), "{sub} --help");
        assert!(stdout(&output).contains(sub), "{}", stdout(&output));
    }
    let output = caia(&["check", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_key_id_is_held_against_the_registry_and_listed() {
    let accounts = tempfile::tempdir().unwrap();
    let body = "title = \"t\"\nvendor = \"v\"\nform = \"free\"\nkey_id = \"acme-main\"\n";
    std::fs::write(accounts.path().join("a.toml"), body).unwrap();
    let keys = accounts.path().join("keys");
    let registry = |id: &str| {
        format!(
            "[[keys]]\nid = \"{id}\"\nkind = \"api-key\"\nholder = {{ env = {{ name = \"ACME_KEY\" }} }}\n"
        )
    };
    let dir = accounts.path().to_str().unwrap();
    let file = keys.to_str().unwrap();
    let check = ["--accounts", dir, "--keys", file, "check"];

    std::fs::write(&keys, registry("acme-main")).unwrap();
    assert!(caia(&check).status.success());

    std::fs::write(&keys, registry("other")).unwrap();
    let out = caia(&check);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("acme-main"), "{}", stderr(&out));

    let listed = stdout(&caia(&["--accounts", dir, "list", "--json"]));
    assert!(listed.contains("\"key_id\":\"acme-main\""), "{listed}");
}

#[test]
fn check_notes_an_account_that_serves_nobody_named() {
    let dir = tempfile::tempdir().unwrap();
    let body = "title = \"t\"\nvendor = \"vend\"\nform = \"free\"\n";
    std::fs::write(dir.path().join("gamma.toml"), body).unwrap();
    let output = caia(&["check", "--accounts", dir.path().to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("account gamma: no serves"),
        "{}",
        stderr(&output)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn list_reports_write_error_on_full_stdout() {
    use std::fs::OpenOptions;
    use std::process::Stdio;

    let (accounts, _vendors) = two_account_fixture();
    let dir = accounts.path().to_str().unwrap();
    for args in [
        &["list", "--accounts", dir][..],
        &["list", "--accounts", dir, "--json"],
    ] {
        let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_caia"))
            .args(args)
            .stdout(Stdio::from(full))
            .output()
            .expect("run caia binary");
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(!output.stderr.is_empty(), "{args:?}: {output:?}");
    }
}

#[test]
fn check_fails_for_unknown_floor_model_and_skips_without_vendors() {
    let accounts = tempfile::tempdir().unwrap();
    let vendors = tempfile::tempdir().unwrap();
    write_vendor(vendors.path(), "anthropic", &["claude-cli"], &["opus"]);
    let body = "title = \"A\"\nvendor = \"anthropic\"\nform = \"subscription\"\nserves = [\"ada@git.example.org\"]\nenabled_access = [\"claude-cli\"]\n[[floors]]\nkind = \"planning\"\nmeter = \"week\"\nmin_percent = 20.0\nmodels = [\"opuss\"]\n";
    std::fs::write(accounts.path().join("alpha.toml"), body).unwrap();

    let out = check_fails(accounts.path(), vendors.path());
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    assert!(stderr(&out).contains("opuss"), "{}", stderr(&out));

    let out = caia(&["check", "--accounts", accounts.path().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
}

#[test]
fn check_json_reports_a_file_that_does_not_load() {
    let (accounts, vendors) = two_account_fixture();
    std::fs::write(accounts.path().join("bad.toml"), "not toml [").unwrap();
    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(report.get("accounts"), Some(&serde_json::Value::Null));
    let error = report["errors"][0].as_str().unwrap();
    assert!(error.contains("bad.toml"), "{error}");

    // The same file without --json keeps its old ending, and wrong usage stays 2.
    let output = check_fails(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(caia(&["check", "--json", "--bogus"]).status.code(), Some(2));

    // The sound fixture still answers with a count and no error.
    std::fs::remove_file(accounts.path().join("bad.toml")).unwrap();
    let output = check_json(accounts.path(), vendors.path());
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(report["accounts"], 2);
}

#[cfg(target_os = "linux")]
#[test]
fn check_json_load_error_reports_write_error_on_full_stdout() {
    use std::fs::OpenOptions;
    use std::process::Stdio;

    let (accounts, vendors) = two_account_fixture();
    std::fs::write(accounts.path().join("bad.toml"), "not toml [").unwrap();
    let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_caia"))
        .args([
            "check",
            "--accounts",
            accounts.path().to_str().unwrap(),
            "--vendors",
            vendors.path().to_str().unwrap(),
            "--json",
        ])
        .stdout(Stdio::from(full))
        .output()
        .expect("run caia binary");
    let err = stderr(&output);
    assert_eq!(output.status.code(), Some(2), "stderr: {err}");
    assert!(!err.contains("panicked"), "stderr: {err}");
    assert!(err.contains("bad.toml"), "stderr: {err}");
    assert!(err.lines().count() >= 2, "stderr: {err}");
}
