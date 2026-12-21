//! Account and entitlement declarations: strict types, loader, and validator.
//!
//! Ported from the account half of `cai-m`'s `data.rs`. Field order, serde attributes, defaults,
//! doc comments, and error wording are kept so the shipped `accounts/*.toml` files parse
//! unchanged and `cai`'s output is unchanged once it switches to this crate.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// Commercial form of an account (data field on `a/`, never a separate letter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BillingForm {
    Free,
    Subscription,
    Metered,
    Credits,
}

impl BillingForm {
    pub fn as_str(self) -> &'static str {
        match self {
            BillingForm::Free => "free",
            BillingForm::Subscription => "subscription",
            BillingForm::Metered => "metered",
            BillingForm::Credits => "credits",
        }
    }
}

impl fmt::Display for BillingForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Data confidentiality zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Zone {
    Public,
    Private,
    Confidential,
}

impl Zone {
    pub fn as_str(self) -> &'static str {
        match self {
            Zone::Public => "public",
            Zone::Private => "private",
            Zone::Confidential => "confidential",
        }
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How the brief is passed to a subprocess (never in argv).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BriefVia {
    #[default]
    Stdin,
    FileArg,
}

// NOTE: The `ObserverConfig`/`ObserverKind` and `MeterKind` copies below are wire-compatible
// local stand-ins for the `cai-o` types, kept so this crate carries no dependency on
// `corbet-ai/cai`. Slice 02 replaces them with the real `cai-o` types once `cai-o` has its
// own repository.

/// How an account pool's remaining quota is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObserverKind {
    #[default]
    None,
    Codexbar,
    AgyUsage,
    Ccusage,
    OpencodeStats,
    Command,
}

impl ObserverKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ObserverKind::None => "none",
            ObserverKind::Codexbar => "codexbar",
            ObserverKind::AgyUsage => "agy-usage",
            ObserverKind::Ccusage => "ccusage",
            ObserverKind::OpencodeStats => "opencode-stats",
            ObserverKind::Command => "command",
        }
    }
}

/// Declared observer configuration attached to an account pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObserverConfig {
    #[serde(default)]
    pub kind: ObserverKind,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_timeout_secs() -> u64 {
    25
}

/// Closed set of recognized quota window meter kinds (never stores raw observer labels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MeterKind {
    #[serde(alias = "weekly")]
    Week,
    #[serde(alias = "5h", alias = "five_hour", alias = "five-hour-window")]
    FiveHour,
    #[serde(alias = "daily")]
    Day,
    #[serde(alias = "session")]
    Session,
}

impl MeterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MeterKind::Week => "week",
            MeterKind::FiveHour => "five-hour",
            MeterKind::Day => "day",
            MeterKind::Session => "session",
        }
    }
}

impl fmt::Display for MeterKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn default_capacity() -> f64 {
    100.0
}

fn default_unit() -> String {
    "percent".into()
}

fn default_max_age_secs() -> u64 {
    // Was `cai_o::DEFAULT_MAX_AGE_SECS`; the literal keeps this crate dependency-free (slice 02
    // replaces the local stand-ins above with the real `cai-o` types).
    900
}

/// Minimum remaining percent on a meter required before an offer serves orders of `kind`.
/// Account-level floor optionally scoped to specific model ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountFloor {
    pub kind: String,
    pub meter: MeterKind,
    pub min_percent: f64,
    #[serde(default)]
    pub models: Vec<String>,
}

/// One quota pool declared on an account (`a/<account>.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolDecl {
    pub id: String,
    #[serde(default)]
    pub quota_groups: Vec<String>,
    #[serde(default = "default_unit")]
    pub unit: String,
    #[serde(default = "default_capacity")]
    pub capacity: f64,
    #[serde(default)]
    pub protected_reserve: f64,
    #[serde(default = "default_max_age_secs")]
    pub max_age_secs: u64,
    #[serde(default)]
    pub unmetered: bool,
    /// Declared parallel lanes for offers on this pool (0 = unlimited).
    #[serde(default)]
    pub lanes: u32,
    #[serde(default)]
    pub shared_with: Vec<String>,
    #[serde(default)]
    pub observer: Option<ObserverConfig>,
    /// Declared cooldown in seconds when a quota refusal reports no reset time.
    #[serde(default)]
    pub retry_after_secs: Option<u64>,
}

/// Account and entitlement declaration (`a/<account>.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
    #[serde(skip)]
    pub name: String,
    pub title: String,
    pub vendor: String,
    pub form: BillingForm,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub enabled_access: Vec<String>,
    #[serde(default)]
    pub models_allow: Vec<String>,
    #[serde(default)]
    pub notes: String,
    /// Review-only account (Astra): never for builds, only reviewer orders. Pure data.
    #[serde(default)]
    pub review_only: bool,
    #[serde(default)]
    pub pools: Vec<PoolDecl>,
    /// Declared cooldown in seconds when a quota refusal reports no reset time.
    #[serde(default)]
    pub retry_after_secs: Option<u64>,
    /// Meter floors required before this account serves matching order kinds.
    #[serde(default)]
    pub floors: Vec<AccountFloor>,
}

/// Validate `argv` templates: `{brief}` is strictly forbidden (never put a brief in argv). Only
/// `{model}` and `{brief_file}` are allowed.
pub fn validate_argv_template(argv: &[String], brief_via: BriefVia, ctx: &str) -> Result<()> {
    let mut has_brief_file = false;
    for arg in argv {
        let mut rest = arg.as_str();
        while let Some(i) = rest.find('{') {
            let after = &rest[i + 1..];
            let Some(j) = after.find('}') else { break };
            let name = &after[..j];
            let word =
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if word {
                if name == "brief" {
                    bail!(
                        "{ctx}: forbidden placeholder {{brief}} in argv; pass brief via stdin or {{brief_file}}"
                    );
                }
                if name == "brief_file" {
                    has_brief_file = true;
                } else if !matches!(name, "model" | "workdir" | "timeout_s") {
                    bail!("{ctx}: unknown placeholder {{{name}}} in {arg:?}");
                }
            }
            rest = &after[j + 1..];
        }
    }
    if brief_via == BriefVia::FileArg && !has_brief_file {
        bail!("{ctx}: brief_via = \"file-arg\" requires {{brief_file}} in argv");
    }
    Ok(())
}

/// Load every `*.toml` account declaration in `dir`, keyed by file stem (the account `name`).
/// A directory with no `.toml` files yields an empty map; an unreadable directory or a parse
/// failure is an error.
pub fn load_accounts(dir: &Path) -> Result<BTreeMap<String, Account>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("account file stem")?
            .to_owned();
        let text = std::fs::read_to_string(&path)?;
        let mut a: Account =
            toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        a.name = name.clone();
        out.insert(name, a);
    }
    Ok(out)
}

/// Validate accounts against the vendor access/model sets and the known floor kinds.
///
/// This is the account half of `Catalog::validate()` in `cai-m`'s `data.rs`, with the vendor
/// sets and known kinds passed in: it reads no vendor files itself.
pub fn validate_accounts(
    accounts: &BTreeMap<String, Account>,
    vendor_access: &BTreeMap<String, HashSet<String>>,
    vendor_models: &BTreeMap<String, HashSet<String>>,
    known_kinds: &HashSet<String>,
) -> Result<()> {
    let validate_floor = |kind: &str, min_percent: f64, ctx: &str| -> Result<()> {
        if kind.trim().is_empty() {
            bail!("{ctx}: floor kind must not be empty");
        }
        if !min_percent.is_finite() || !(0.0..=100.0).contains(&min_percent) {
            bail!("{ctx}: floor min_percent {min_percent} must be finite in 0..=100");
        }
        if kind != "*" && !known_kinds.is_empty() && !known_kinds.contains(kind) {
            bail!("{ctx}: floor kind {kind:?} not declared in p/kinds.toml or p/kinds/");
        }
        Ok(())
    };

    let mut pool_ids = HashSet::new();
    for account in accounts.values() {
        if !vendor_access.contains_key(&account.vendor)
            && !vendor_models.contains_key(&account.vendor)
        {
            bail!(
                "account {}: unknown vendor {:?}",
                account.name,
                account.vendor
            );
        }
        let empty: HashSet<String> = HashSet::new();
        let v_access = vendor_access.get(&account.vendor).unwrap_or(&empty);
        for aid in &account.enabled_access {
            if !v_access.contains(aid) {
                bail!(
                    "account {}: enabled_access {:?} not declared on vendor {}",
                    account.name,
                    aid,
                    account.vendor
                );
            }
        }
        let v_models = vendor_models.get(&account.vendor).unwrap_or(&empty);
        for mid in &account.models_allow {
            if !v_models.contains(mid) {
                bail!(
                    "account {}: models_allow {:?} not declared on vendor {}",
                    account.name,
                    mid,
                    account.vendor
                );
            }
        }
        for f in &account.floors {
            validate_floor(&f.kind, f.min_percent, &format!("account {}", account.name))?;
        }
        for pool in &account.pools {
            if !pool_ids.insert(pool.id.as_str()) {
                bail!("duplicate pool id {:?} across accounts", pool.id);
            }
            if pool.protected_reserve < 0.0 || !pool.protected_reserve.is_finite() {
                bail!(
                    "account {}: pool {} has invalid protected_reserve",
                    account.name,
                    pool.id
                );
            }
            if pool.capacity < 0.0 || !pool.capacity.is_finite() {
                bail!(
                    "account {}: pool {} has invalid capacity",
                    account.name,
                    pool.id
                );
            }
            if pool.max_age_secs == 0 {
                bail!(
                    "account {}: pool {} has max_age_secs = 0 (must be > 0)",
                    account.name,
                    pool.id
                );
            }
            let mut seen_shared = HashSet::new();
            for other in &pool.shared_with {
                if !accounts.contains_key(other) {
                    bail!(
                        "account {}: pool {} shared_with unknown account {:?}",
                        account.name,
                        pool.id,
                        other
                    );
                }
                if other == &account.name {
                    bail!(
                        "account {}: pool {} shared_with must not list owning account",
                        account.name,
                        pool.id
                    );
                }
                if !seen_shared.insert(other.as_str()) {
                    bail!(
                        "account {}: pool {} has duplicate shared_with {:?}",
                        account.name,
                        pool.id,
                        other
                    );
                }
            }
            if let Some(obs) = &pool.observer
                && !obs.argv.is_empty()
            {
                validate_argv_template(
                    &obs.argv,
                    BriefVia::Stdin,
                    &format!("account {} pool {} observer", account.name, pool.id),
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(id: &str) -> PoolDecl {
        PoolDecl {
            id: id.into(),
            quota_groups: vec![],
            unit: "percent".into(),
            capacity: 100.0,
            protected_reserve: 0.0,
            max_age_secs: 900,
            unmetered: false,
            lanes: 0,
            shared_with: vec![],
            observer: None,
            retry_after_secs: None,
        }
    }

    fn account(name: &str) -> Account {
        Account {
            name: name.into(),
            title: "Title".into(),
            vendor: "vend".into(),
            form: BillingForm::Free,
            zones: vec![],
            enabled_access: vec![],
            models_allow: vec![],
            notes: String::new(),
            review_only: false,
            pools: vec![],
            retry_after_secs: None,
            floors: vec![],
        }
    }

    fn vendor_sets() -> (
        BTreeMap<String, HashSet<String>>,
        BTreeMap<String, HashSet<String>>,
    ) {
        let mut access = BTreeMap::new();
        access.insert(
            "vend".to_owned(),
            HashSet::from(["acc1".to_owned(), "acc2".to_owned()]),
        );
        let mut models = BTreeMap::new();
        models.insert(
            "vend".to_owned(),
            HashSet::from(["m1".to_owned(), "m2".to_owned()]),
        );
        (access, models)
    }

    fn map_of(accounts: Vec<Account>) -> BTreeMap<String, Account> {
        accounts.into_iter().map(|a| (a.name.clone(), a)).collect()
    }

    fn validate(accounts: &BTreeMap<String, Account>) -> Result<()> {
        let (access, models) = vendor_sets();
        validate_accounts(accounts, &access, &models, &HashSet::new())
    }

    #[test]
    fn valid_account_passes() {
        let mut a = account("one");
        a.enabled_access = vec!["acc1".into()];
        a.models_allow = vec!["m1".into()];
        a.pools = vec![pool("one/p")];
        validate(&map_of(vec![a])).unwrap();
    }

    #[test]
    fn rejects_unknown_vendor() {
        let mut a = account("one");
        a.vendor = "nope".into();
        let err = validate(&map_of(vec![a])).unwrap_err().to_string();
        assert!(err.contains("unknown vendor"), "{err}");
    }

    #[test]
    fn rejects_unknown_access() {
        let mut a = account("one");
        a.enabled_access = vec!["missing".into()];
        let err = validate(&map_of(vec![a])).unwrap_err().to_string();
        assert!(err.contains("enabled_access"), "{err}");
    }

    #[test]
    fn rejects_unknown_model() {
        let mut a = account("one");
        a.models_allow = vec!["missing".into()];
        let err = validate(&map_of(vec![a])).unwrap_err().to_string();
        assert!(err.contains("models_allow"), "{err}");
    }

    #[test]
    fn rejects_duplicate_pool_id() {
        let mut a = account("one");
        a.pools = vec![pool("dup/p")];
        let mut b = account("two");
        b.pools = vec![pool("dup/p")];
        let err = validate(&map_of(vec![a, b])).unwrap_err().to_string();
        assert!(err.contains("duplicate pool id"), "{err}");
    }

    #[test]
    fn rejects_negative_reserve_and_capacity() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.protected_reserve = -1.0;
        a.pools = vec![p];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("protected_reserve")
        );

        let mut a = account("one");
        let mut p = pool("one/p");
        p.capacity = -5.0;
        a.pools = vec![p];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("capacity")
        );
    }

    #[test]
    fn rejects_zero_max_age() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.max_age_secs = 0;
        a.pools = vec![p];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("max_age_secs = 0")
        );
    }

    #[test]
    fn rejects_self_and_duplicate_shared_with() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.shared_with = vec!["one".into()];
        a.pools = vec![p];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("must not list owning account")
        );

        let mut a = account("one");
        let mut p = pool("one/p");
        p.shared_with = vec!["two".into(), "two".into()];
        a.pools = vec![p];
        let b = account("two");
        assert!(
            validate(&map_of(vec![a, b]))
                .unwrap_err()
                .to_string()
                .contains("duplicate shared_with")
        );
    }

    #[test]
    fn rejects_unknown_shared_with() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.shared_with = vec!["ghost".into()];
        a.pools = vec![p];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("shared_with unknown account")
        );
    }

    #[test]
    fn rejects_bad_floor_percent_and_unknown_kind() {
        let mut a = account("one");
        a.floors = vec![AccountFloor {
            kind: "planning".into(),
            meter: MeterKind::Week,
            min_percent: 150.0,
            models: vec![],
        }];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("min_percent")
        );

        let mut a = account("one");
        a.floors = vec![AccountFloor {
            kind: "bogus".into(),
            meter: MeterKind::Day,
            min_percent: 10.0,
            models: vec![],
        }];
        let known: HashSet<String> = HashSet::from(["planning".to_owned()]);
        let (access, models) = vendor_sets();
        let err = validate_accounts(&map_of(vec![a]), &access, &models, &known)
            .unwrap_err()
            .to_string();
        assert!(err.contains("floor kind"), "{err}");
    }

    #[test]
    fn rejects_empty_floor_kind() {
        let mut a = account("one");
        a.floors = vec![AccountFloor {
            kind: " ".into(),
            meter: MeterKind::Session,
            min_percent: 10.0,
            models: vec![],
        }];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("must not be empty")
        );
    }

    #[test]
    fn rejects_observer_argv_with_brief_placeholder() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.observer = Some(ObserverConfig {
            kind: ObserverKind::Command,
            provider: None,
            group: None,
            argv: vec!["tool".into(), "{brief}".into()],
            timeout_secs: 25,
        });
        a.pools = vec![p];
        assert!(
            validate(&map_of(vec![a]))
                .unwrap_err()
                .to_string()
                .contains("forbidden placeholder")
        );
    }

    #[test]
    fn load_accounts_reads_temp_dir_and_rejects_malformed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("alpha.toml"),
            "title = \"A\"\nvendor = \"vend\"\nform = \"free\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("beta.toml"),
            "title = \"B\"\nvendor = \"vend\"\nform = \"subscription\"\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("ignored.txt"), "not toml").unwrap();
        let loaded = load_accounts(dir.path()).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded["alpha"].name, "alpha");
        assert_eq!(loaded["beta"].form, BillingForm::Subscription);

        std::fs::write(dir.path().join("bad.toml"), "title = [\n").unwrap();
        let err = load_accounts(dir.path()).unwrap_err();
        let chain = format!("{err:#}");
        assert!(chain.contains("bad.toml"), "{chain}");
    }

    #[test]
    fn load_accounts_empty_dir_is_empty_map() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_accounts(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn meter_kind_aliases_and_observer_defaults() {
        let f: AccountFloor =
            toml::from_str("kind = \"*\"\nmeter = \"weekly\"\nmin_percent = 5.0\n").unwrap();
        assert_eq!(f.meter, MeterKind::Week);
        let f: AccountFloor =
            toml::from_str("kind = \"*\"\nmeter = \"5h\"\nmin_percent = 5.0\n").unwrap();
        assert_eq!(f.meter, MeterKind::FiveHour);
        assert_eq!(MeterKind::FiveHour.as_str(), "five-hour");
        let obs: ObserverConfig = toml::from_str("kind = \"agy-usage\"\n").unwrap();
        assert_eq!(obs.timeout_secs, 25);
        assert_eq!(obs.kind, ObserverKind::AgyUsage);
    }
}
