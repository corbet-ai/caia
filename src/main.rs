//! `caia` binary: read-only inspection and validation of account declarations.
//!
//! The binary is read-only: it never observes quotas, never reserves slots, and never writes
//! state. It loads a directory of account declarations, optionally validates them against
//! vendor access/model sets read from a vendors directory, and prints a human table or JSON.

use std::collections::{BTreeMap, HashSet};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use caia::{load_accounts, validate_accounts, validate_keys};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

/// Accounts and entitlements (form is data): inspect and validate account declarations.
#[derive(Parser)]
#[command(name = "caia", version)]
struct Cli {
    /// Directory of account declarations.
    #[arg(long, global = true, default_value = "accounts")]
    accounts: PathBuf,
    /// Directory of vendor declarations, for vendor cross-checks in `check`.
    #[arg(long, global = true)]
    vendors: Option<PathBuf>,
    /// `caik` key registry, against which `check` holds each account's `key_id`.
    #[arg(long, global = true)]
    keys: Option<PathBuf>,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Validate account declarations.
    Check {
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List account declarations.
    List {
        /// Print the table as JSON.
        #[arg(long)]
        json: bool,
    },
}

/// Minimal vendor view for the CLI's cross-checks: the file stem is the vendor name, and only
/// the access and model ids are needed. Unknown and extra fields are ignored so shipped-shaped
/// vendor files parse without porting the full vendor types here.
#[derive(Debug, Deserialize)]
struct VendorLite {
    #[serde(default)]
    access: Vec<LiteId>,
    #[serde(default)]
    models: Vec<LiteId>,
}

#[derive(Debug, Deserialize)]
struct LiteId {
    id: String,
}

type VendorSets = (
    BTreeMap<String, HashSet<String>>,
    BTreeMap<String, HashSet<String>>,
);

fn load_vendor_sets(dir: &Path) -> Result<VendorSets> {
    let mut access: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    let mut models: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("vendor file stem")?
            .to_owned();
        let text = std::fs::read_to_string(&path)?;
        let vendor: VendorLite =
            toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        access.insert(
            name.clone(),
            vendor.access.iter().map(|a| a.id.clone()).collect(),
        );
        models.insert(name, vendor.models.iter().map(|m| m.id.clone()).collect());
    }
    Ok((access, models))
}

#[derive(Serialize)]
struct CheckReport {
    accounts: usize,
    errors: Vec<String>,
    /// Reset times and plan sizes nobody has dated: no error.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notices: Vec<String>,
}

#[derive(Serialize)]
struct ListRow {
    name: String,
    title: String,
    vendor: String,
    form: String,
    zones: Vec<String>,
    pools: Vec<String>,
    enabled_access: Vec<String>,
    review_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_id: Option<String>,
}

fn run_cli(cli: Cli) -> Result<ExitCode> {
    let accounts = load_accounts(&cli.accounts)?;
    match cli.command {
        Cmd::Check { json } => {
            let (vendor_access, vendor_models, known_kinds) = match &cli.vendors {
                Some(dir) => {
                    let (access, models) = load_vendor_sets(dir)?;
                    (access, models, HashSet::new())
                }
                None => {
                    eprintln!("caia: note: vendor cross-checks skipped (no --vendors given)");
                    (BTreeMap::new(), BTreeMap::new(), HashSet::new())
                }
            };
            // Without vendors, `validate_accounts` would also reject every account for an
            // unknown vendor; synthesize the declared vendor/access/model sets from the
            // accounts themselves so only the vendor-independent rules are enforced.
            let (vendor_access, vendor_models) = if cli.vendors.is_none() {
                let mut access: BTreeMap<String, HashSet<String>> = BTreeMap::new();
                let mut models: BTreeMap<String, HashSet<String>> = BTreeMap::new();
                for account in accounts.values() {
                    // Register the vendor even when it declares no access/models, so the
                    // vendor-known check passes while every listed id is trivially declared.
                    access
                        .entry(account.vendor.clone())
                        .or_default()
                        .extend(account.enabled_access.iter().cloned());
                    models
                        .entry(account.vendor.clone())
                        .or_default()
                        .extend(account.models_allow.iter().cloned());
                }
                (access, models)
            } else {
                (vendor_access, vendor_models)
            };
            let mut errors =
                validate_accounts(&accounts, &vendor_access, &vendor_models, &known_kinds)?;
            match &cli.keys {
                Some(file) => {
                    let registry = caik::Registry::load(file)
                        .with_context(|| format!("cannot load {}", file.display()))?;
                    errors.extend(validate_keys(&accounts, &registry));
                }
                None if accounts.values().any(|a| a.key_id.is_some()) => {
                    eprintln!("caia: note: key_id cross-check skipped (no --keys given)");
                }
                None => {}
            }
            let notices: Vec<String> = accounts
                .values()
                .filter(|a| a.undated() > 0)
                .map(|a| {
                    format!(
                        "account {}: {} reset time or plan size facts without as_of and source",
                        a.name,
                        a.undated()
                    )
                })
                .collect();
            if !json {
                for notice in &notices {
                    eprintln!("notice: {notice}");
                }
            }
            if json {
                let report = CheckReport {
                    notices,
                    accounts: accounts.len(),
                    errors: errors.clone(),
                };
                println!("{}", serde_json::to_string(&report)?);
            } else if errors.is_empty() {
                println!("ok: {} account(s) valid", accounts.len());
            } else {
                for error in &errors {
                    eprintln!("{error}");
                }
            }
            Ok(if errors.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Cmd::List { json } => {
            let stdout = io::stdout();
            let mut out = BufWriter::new(stdout.lock());
            if json {
                let rows: Vec<ListRow> = accounts.values().map(list_row).collect();
                writeln!(out, "{}", serde_json::to_string(&rows)?)?;
            } else {
                writeln!(out, "name vendor form zones pools enabled_access")?;
                for account in accounts.values() {
                    let row = list_row(account);
                    writeln!(
                        out,
                        "{} {} {} {} {} {}",
                        row.name,
                        row.vendor,
                        row.form,
                        join_or_dash(&row.zones),
                        join_or_dash(&row.pools),
                        join_or_dash(&row.enabled_access),
                    )?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn join_or_dash(values: &[String]) -> String {
    if values.is_empty() {
        "-".to_owned()
    } else {
        values.join(",")
    }
}

fn list_row(account: &caia::Account) -> ListRow {
    ListRow {
        name: account.name.clone(),
        title: account.title.clone(),
        vendor: account.vendor.clone(),
        form: account.form.as_str().to_owned(),
        zones: account
            .zones
            .iter()
            .map(|z| z.as_str().to_owned())
            .collect(),
        pools: account.pools.iter().map(|p| p.id.clone()).collect(),
        enabled_access: account.enabled_access.clone(),
        review_only: account.review_only,
        key_id: account.key_id.clone(),
    }
}

fn main() -> ExitCode {
    match run_cli(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            // clap parse errors exit 2 inside `Cli::parse`; reaching here means
            // loading or serialisation failed.
            eprintln!("caia: {e:#}");
            ExitCode::from(2)
        }
    }
}
