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
use caia::{load_accounts_strict, validate_accounts, validate_keys};
use clap::{Parser, Subcommand};
use serde::Serialize;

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

type VendorSets = (
    BTreeMap<String, HashSet<String>>,
    BTreeMap<String, HashSet<String>>,
);

fn load_vendor_sets(dir: &Path) -> Result<VendorSets> {
    let mut access = BTreeMap::new();
    let mut models = BTreeMap::new();
    for (name, vendor) in caiv::load_vendors(dir)? {
        let ids: HashSet<String> = vendor.access.into_iter().map(|a| a.id).collect();
        access.insert(name.clone(), ids);
        models.insert(name, vendor.models.into_iter().map(|m| m.id).collect());
    }
    Ok((access, models))
}

#[derive(Serialize)]
struct CheckReport {
    /// `null` when the check could not be run: nothing was counted.
    accounts: Option<usize>,
    errors: Vec<String>,
    /// Accounts for nobody named, and reset times and plan sizes nobody has dated: no error.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    off: Option<caia::Off>,
    #[serde(skip_serializing_if = "Option::is_none")]
    serves: Option<Vec<String>>,
}

fn run_cli(cli: Cli) -> Result<ExitCode> {
    let accounts = load_accounts_strict(&cli.accounts)?;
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
                    models.entry(account.vendor.clone()).or_default().extend(
                        account
                            .models_allow
                            .iter()
                            .chain(account.floors.iter().flat_map(|f| f.models.iter()))
                            .cloned(),
                    );
                }
                (access, models)
            } else {
                (vendor_access, vendor_models)
            };
            let mut errors =
                validate_accounts(&accounts, &vendor_access, &vendor_models, &known_kinds);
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
            let unnamed = accounts.values().filter(|a| a.serves.is_none()).map(|a| {
                format!(
                    "account {}: no serves: a job that names its requester is not offered it",
                    a.name
                )
            });
            let undated = accounts.values().filter(|a| a.undated() > 0).map(|a| {
                format!(
                    "account {}: {} reset time or plan size facts without as_of and source",
                    a.name,
                    a.undated()
                )
            });
            let notices: Vec<String> = unnamed.chain(undated).collect();
            if !json {
                for notice in &notices {
                    eprintln!("notice: {notice}");
                }
            }
            if json {
                let report = CheckReport {
                    notices,
                    accounts: Some(accounts.len()),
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
                    let off = row
                        .off
                        .as_ref()
                        .map(|off| format!(" (off since {})", off.since))
                        .unwrap_or_default();
                    writeln!(
                        out,
                        "{} {} {} {} {} {}{off}",
                        row.name,
                        row.vendor,
                        row.form,
                        join_or_dash(&row.zones),
                        join_or_dash(&row.pools),
                        join_or_dash(&row.enabled_access),
                    )?;
                }
            }
            out.flush()?;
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
        off: account.off.clone(),
        serves: account.serves.clone(),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json_check = matches!(cli.command, Cmd::Check { json: true });
    match run_cli(cli) {
        Ok(code) => code,
        Err(e) => {
            // clap parse errors exit 2 inside `Cli::parse`; reaching here means
            // loading or serialisation failed.
            eprintln!("caia: {e:#}");
            if !json_check {
                return ExitCode::from(2);
            }
            // Whoever asked for JSON gets the reason as JSON too.
            let report = CheckReport {
                accounts: None,
                errors: vec![format!("{e:#}")],
                notices: Vec::new(),
            };
            let mut out = io::stdout().lock();
            if let Err(err) = serde_json::to_writer(&mut out, &report)
                .map_err(io::Error::from)
                .and_then(|()| writeln!(out))
                .and_then(|()| out.flush())
            {
                eprintln!("caia: {err}");
                return ExitCode::from(2);
            }
            ExitCode::from(1)
        }
    }
}
