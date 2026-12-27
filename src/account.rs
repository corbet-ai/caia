//! Account and entitlement declarations: strict types, loader, and validator.
//!
//! Ported from the account half of `cai-m`'s `data.rs`. Field order, serde attributes, defaults,
//! doc comments, and error wording are kept so the shipped `accounts/*.toml` files parse
//! unchanged and `cai`'s output is unchanged once it switches to this crate.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use caik::{Holder, KeyKind, KeyRef, Registry};
use caio::{MeterKind, ObserverConfig};
use caiv::{BriefVia, validate_argv_template};
use caiz::Zone;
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

fn default_capacity() -> f64 {
    100.0
}

fn default_unit() -> String {
    "percent".into()
}

fn default_max_age_secs() -> u64 {
    caio::DEFAULT_MAX_AGE_SECS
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
    /// Day the facts here were read, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    /// Where they were read: an address or a command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// An account that is switched off. It is never offered by itself, not even when it is the
/// only one that could serve; a job may still name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Off {
    /// Day it was switched off, `YYYY-MM-DD`.
    pub since: String,
    /// Why.
    pub reason: String,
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
    /// The id of this account's key in `caik`'s registry, which says where the secret lies.
    /// Never the secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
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
    /// Who may use this account: persons `<login>@<forge host>` and organisations
    /// `<forge host>/<org>`. It serves a job whose requester, or the organisation of whose
    /// repository, is listed. Once a job names its requester, an account without it is not
    /// offered. A right: a reader that does not know it must refuse the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serves: Option<Vec<String>>,
    /// Present: the account is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<Off>,
    #[serde(default)]
    pub pools: Vec<PoolDecl>,
    /// Declared cooldown in seconds when a quota refusal reports no reset time.
    #[serde(default)]
    pub retry_after_secs: Option<u64>,
    /// Meter floors required before this account serves matching order kinds.
    #[serde(default)]
    pub floors: Vec<AccountFloor>,
    /// Day the facts here were read, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    /// Where they were read: an address or a command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Whether `text` names a person `<login>@<forge host>` or an organisation
/// `<forge host>/<org>`, in lower case. A person is spelled as `caie` takes a reviewer: a
/// bot's login ends in `[bot]`.
fn is_party(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    // Letters and digits at both ends, `also` between them.
    let part = |s: &str, also: &str| {
        s.starts_with(plain)
            && s.ends_with(plain)
            && s.chars().all(|c| plain(c) || also.contains(c))
    };
    let host = |s: &str| s.contains('.') && s.split('.').all(|label| part(label, "-"));
    match (text.split_once('@'), text.split_once('/')) {
        (Some((login, at)), None) => {
            part(login.strip_suffix("[bot]").unwrap_or(login), "-_.") && host(at)
        }
        (None, Some((at, org))) => {
            host(at) && org.starts_with(plain) && org.chars().all(|c| plain(c) || "._-".contains(c))
        }
        _ => false,
    }
}

/// Whether `text` is a calendar day written `YYYY-MM-DD`.
fn is_day(text: &str) -> bool {
    text.len() == 10
        && text
            .parse::<toml::value::Datetime>()
            .is_ok_and(|d| d.date.is_some() && d.time.is_none())
}

/// An `as_of` or `source` that says something.
fn stated(value: &Option<String>) -> bool {
    value.as_deref().is_some_and(|v| !v.trim().is_empty())
}

impl Account {
    /// What ages and is not dated: the reset times and plan sizes (a capacity in another
    /// unit than percent) with no `as_of` and `source`, their pool's or the account's. A
    /// notice, no error.
    pub fn undated(&self) -> usize {
        let account_dated = stated(&self.as_of) && stated(&self.source);
        let account = usize::from(self.retry_after_secs.is_some() && !account_dated);
        let pools: usize = self
            .pools
            .iter()
            .filter(|p| {
                let pool_dated = (stated(&p.as_of) && stated(&p.source))
                    || (!stated(&p.as_of) && !stated(&p.source) && account_dated);
                !pool_dated
            })
            .map(|p| {
                usize::from(p.retry_after_secs.is_some()) + usize::from(p.unit != default_unit())
            })
            .sum();
        account + pools
    }
}

/// A parse error without the text it is about: a secret may have been pasted into an
/// account file, and `caia` must not print one.
fn without_values(e: &toml::de::Error, text: &str) -> String {
    let message = e.message();
    // Names of our fields are ours to say. An unknown field's name is the file's, and
    // of a refused value only what was expected may be told.
    let typed = ["invalid type:", "invalid value:", "unknown variant "];
    let what = if message.starts_with("missing field ") {
        message.to_owned()
    } else if message.starts_with("unknown field ") {
        // The last one is serde's own, whatever the name holds.
        match message.rsplit_once(", expected ") {
            Some((_, expected)) => format!("unknown field, expected {expected}"),
            None => "unknown field".to_owned(),
        }
    } else {
        match message.rsplit_once(", expected ") {
            Some((_, expected)) if typed.iter().any(|t| message.starts_with(t)) => {
                format!("invalid value, expected {expected}")
            }
            _ => "invalid value or syntax".to_owned(),
        }
    };
    let at = e.span().map_or(0, |span| span.start).min(text.len());
    let line = text.as_bytes()[..at]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1;
    format!("line {line}: {what}")
}

/// Whether `caik` would take `id` as the id of a key: its rules, which also refuse what
/// looks like secret material.
fn is_key_id(id: &str) -> bool {
    KeyRef {
        id: id.to_owned(),
        kind: KeyKind::ApiKey,
        holder: Holder::EnvVar { name: "X".into() },
        rotation: Default::default(),
    }
    .validate()
    .is_ok()
}

/// One violation per account whose `key_id` is no key of `registry`.
pub fn validate_keys(accounts: &BTreeMap<String, Account>, registry: &Registry) -> Vec<String> {
    accounts
        .values()
        .filter_map(|a| {
            let id = a.key_id.as_deref()?;
            (!registry.keys.iter().any(|k| k.id == id)).then(|| {
                format!(
                    "account {}: key_id {id:?} is not in the key registry",
                    a.name
                )
            })
        })
        .collect()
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
        let wrong =
            |e: toml::de::Error| anyhow!("parse {}: {}", path.display(), without_values(&e, &text));
        // The file is the owner's own, so a field nobody reads is a mistake in it. Every type
        // here refuses one itself but `caio`'s observer, which others read more leniently.
        let mut unknown = false;
        let mut a: Account =
            serde_ignored::deserialize(toml::Deserializer::parse(&text).map_err(wrong)?, |_| {
                unknown = true
            })
            .map_err(wrong)?;
        if unknown {
            bail!(
                "parse {}: unknown field in a pool's observer",
                path.display()
            );
        }
        if a.key_id.as_deref().is_some_and(|id| !is_key_id(id)) {
            bail!("parse {}: key_id is no key id", path.display());
        }
        if a.serves
            .as_ref()
            .is_some_and(|who| who.is_empty() || !who.iter().all(|one| is_party(one)))
        {
            bail!(
                "parse {}: serves needs entries, each <login>@<forge host> or <forge host>/<org> in lower case",
                path.display()
            );
        }
        if a.off
            .as_ref()
            .is_some_and(|off| !is_day(&off.since) || off.reason.trim().is_empty())
        {
            bail!(
                "parse {}: off needs since (YYYY-MM-DD) and a reason",
                path.display()
            );
        }
        let days = std::iter::once(&a.as_of).chain(a.pools.iter().map(|p| &p.as_of));
        if days.flatten().any(|day| !is_day(day)) {
            bail!("parse {}: as_of is not a day, YYYY-MM-DD", path.display());
        }
        a.name = name.clone();
        out.insert(name, a);
    }
    Ok(out)
}

/// Validate accounts against the vendor access/model sets and the known floor kinds, collecting
/// every violation across all accounts (empty `Vec` when valid). Each violation's message is kept
/// verbatim.
///
/// This is the account half of `Catalog::validate()` in `cai-m`'s `data.rs`, with the vendor
/// sets and known kinds passed in: it reads no vendor files itself.
pub fn validate_accounts(
    accounts: &BTreeMap<String, Account>,
    vendor_access: &BTreeMap<String, HashSet<String>>,
    vendor_models: &BTreeMap<String, HashSet<String>>,
    known_kinds: &HashSet<String>,
) -> Result<Vec<String>> {
    let mut errors = Vec::new();
    let validate_floor = |kind: &str, min_percent: f64, ctx: &str, errors: &mut Vec<String>| {
        let kind_empty = kind.trim().is_empty();
        if kind_empty {
            errors.push(format!("{ctx}: floor kind must not be empty"));
        }
        if !min_percent.is_finite() || !(0.0..=100.0).contains(&min_percent) {
            errors.push(format!(
                "{ctx}: floor min_percent {min_percent} must be finite in 0..=100"
            ));
        }
        if !kind_empty && kind != "*" && !known_kinds.is_empty() && !known_kinds.contains(kind) {
            errors.push(format!(
                "{ctx}: floor kind {kind:?} not declared in p/kinds.toml or p/kinds/"
            ));
        }
    };

    let mut pool_ids = HashSet::new();
    for account in accounts.values() {
        if !vendor_access.contains_key(&account.vendor)
            && !vendor_models.contains_key(&account.vendor)
        {
            errors.push(format!(
                "account {}: unknown vendor {:?}",
                account.name, account.vendor
            ));
        } else {
            let empty: HashSet<String> = HashSet::new();
            let v_access = vendor_access.get(&account.vendor).unwrap_or(&empty);
            for aid in &account.enabled_access {
                if !v_access.contains(aid) {
                    errors.push(format!(
                        "account {}: enabled_access {:?} not declared on vendor {}",
                        account.name, aid, account.vendor
                    ));
                }
            }
            let v_models = vendor_models.get(&account.vendor).unwrap_or(&empty);
            for mid in &account.models_allow {
                if !v_models.contains(mid) {
                    errors.push(format!(
                        "account {}: models_allow {:?} not declared on vendor {}",
                        account.name, mid, account.vendor
                    ));
                }
            }
            for f in &account.floors {
                for mid in &f.models {
                    if !v_models.contains(mid) {
                        errors.push(format!(
                            "account {}: floor model {:?} not declared on vendor {}",
                            account.name, mid, account.vendor
                        ));
                    }
                }
            }
        }
        let floor_ctx = format!("account {}", account.name);
        for f in &account.floors {
            validate_floor(&f.kind, f.min_percent, &floor_ctx, &mut errors);
        }
        for pool in &account.pools {
            if !pool_ids.insert(pool.id.as_str()) {
                errors.push(format!("duplicate pool id {:?} across accounts", pool.id));
            }
            let reserve_ok = pool.protected_reserve >= 0.0 && pool.protected_reserve.is_finite();
            if !reserve_ok {
                errors.push(format!(
                    "account {}: pool {} has invalid protected_reserve",
                    account.name, pool.id
                ));
            }
            let capacity_ok = pool.capacity >= 0.0 && pool.capacity.is_finite();
            if !capacity_ok {
                errors.push(format!(
                    "account {}: pool {} has invalid capacity",
                    account.name, pool.id
                ));
            }
            if reserve_ok && capacity_ok && pool.protected_reserve > pool.capacity {
                errors.push(format!(
                    "account {}: pool {} has protected_reserve ({}) exceeding capacity ({})",
                    account.name, pool.id, pool.protected_reserve, pool.capacity
                ));
            }
            if pool.max_age_secs == 0 {
                errors.push(format!(
                    "account {}: pool {} has max_age_secs = 0 (must be > 0)",
                    account.name, pool.id
                ));
            }
            let mut seen_shared = HashSet::new();
            for other in &pool.shared_with {
                if !accounts.contains_key(other) {
                    errors.push(format!(
                        "account {}: pool {} shared_with unknown account {:?}",
                        account.name, pool.id, other
                    ));
                }
                if other == &account.name {
                    errors.push(format!(
                        "account {}: pool {} shared_with must not list owning account",
                        account.name, pool.id
                    ));
                }
                if !seen_shared.insert(other.as_str()) {
                    errors.push(format!(
                        "account {}: pool {} has duplicate shared_with {:?}",
                        account.name, pool.id, other
                    ));
                }
            }
            if let Some(obs) = &pool.observer
                && !obs.argv.is_empty()
                && let Err(e) = validate_argv_template(
                    &obs.argv,
                    BriefVia::Stdin,
                    &format!("account {} pool {} observer", account.name, pool.id),
                )
            {
                // caiv repeats an unknown placeholder and its argument; in an account
                // file either may be a pasted secret.
                let text = format!("{e:#}");
                errors.push(match text.split_once(": unknown placeholder ") {
                    Some((at, _)) => format!("{at}: unknown placeholder in observer argv"),
                    None => text,
                });
            }
        }
    }
    Ok(errors)
}

#[cfg(test)]
mod tests {
    use caio::ObserverKind;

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
            as_of: None,
            source: None,
        }
    }

    fn account(name: &str) -> Account {
        Account {
            name: name.into(),
            title: "Title".into(),
            vendor: "vend".into(),
            form: BillingForm::Free,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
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

    fn validate(accounts: &BTreeMap<String, Account>) -> Result<Vec<String>> {
        let (access, models) = vendor_sets();
        validate_accounts(accounts, &access, &models, &HashSet::new())
    }

    #[test]
    fn valid_account_passes() {
        let mut a = account("one");
        a.enabled_access = vec!["acc1".into()];
        a.models_allow = vec!["m1".into()];
        a.pools = vec![pool("one/p")];
        assert!(validate(&map_of(vec![a])).unwrap().is_empty());
    }

    #[test]
    fn rejects_unknown_vendor() {
        let mut a = account("one");
        a.vendor = "nope".into();
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("unknown vendor"), "{}", errors[0]);
    }

    #[test]
    fn unknown_vendor_skips_access_and_models_but_checks_floors_and_pools() {
        let mut a = account("one");
        a.vendor = "nope".into();
        a.enabled_access = vec!["acc1".into()];
        a.models_allow = vec!["m1".into()];
        a.floors = vec![AccountFloor {
            kind: "planning".into(),
            meter: MeterKind::Week,
            min_percent: 150.0,
            models: vec![],
        }];
        let mut p = pool("one/p");
        p.max_age_secs = 0;
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(
            errors,
            vec![
                "account one: unknown vendor \"nope\"",
                "account one: floor min_percent 150 must be finite in 0..=100",
                "account one: pool one/p has max_age_secs = 0 (must be > 0)",
            ]
        );
    }

    #[test]
    fn rejects_unknown_access() {
        let mut a = account("one");
        a.enabled_access = vec!["missing".into()];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("enabled_access"), "{}", errors[0]);
    }

    #[test]
    fn rejects_unknown_model() {
        let mut a = account("one");
        a.models_allow = vec!["missing".into()];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("models_allow"), "{}", errors[0]);
    }

    #[test]
    fn rejects_duplicate_pool_id() {
        let mut a = account("one");
        a.pools = vec![pool("dup/p")];
        let mut b = account("two");
        b.pools = vec![pool("dup/p")];
        let errors = validate(&map_of(vec![a, b])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("duplicate pool id"), "{}", errors[0]);
    }

    #[test]
    fn rejects_negative_reserve_and_capacity() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.protected_reserve = -1.0;
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("invalid protected_reserve"),
            "{}",
            errors[0]
        );

        let mut a = account("one");
        let mut p = pool("one/p");
        p.capacity = -5.0;
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("invalid capacity"), "{}", errors[0]);
    }

    #[test]
    fn rejects_zero_max_age() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.max_age_secs = 0;
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("max_age_secs = 0"), "{}", errors[0]);
    }

    #[test]
    fn rejects_self_and_duplicate_shared_with() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.shared_with = vec!["one".into()];
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("must not list owning account"),
            "{}",
            errors[0]
        );

        let mut a = account("one");
        let mut p = pool("one/p");
        p.shared_with = vec!["two".into(), "two".into()];
        a.pools = vec![p];
        let b = account("two");
        let errors = validate(&map_of(vec![a, b])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("duplicate shared_with"), "{}", errors[0]);
    }

    #[test]
    fn rejects_unknown_shared_with() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.shared_with = vec!["ghost".into()];
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("shared_with unknown account"),
            "{}",
            errors[0]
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
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("min_percent"), "{}", errors[0]);

        let mut a = account("one");
        a.floors = vec![AccountFloor {
            kind: "bogus".into(),
            meter: MeterKind::Day,
            min_percent: 10.0,
            models: vec![],
        }];
        let known: HashSet<String> = HashSet::from(["planning".to_owned()]);
        let (access, models) = vendor_sets();
        let errors = validate_accounts(&map_of(vec![a]), &access, &models, &known).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("floor kind"), "{}", errors[0]);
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
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("must not be empty"), "{}", errors[0]);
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
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("forbidden placeholder"), "{}", errors[0]);
    }

    #[test]
    fn an_unknown_observer_placeholder_is_not_repeated() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.observer = Some(ObserverConfig {
            kind: ObserverKind::Command,
            provider: None,
            group: None,
            argv: vec!["tool".into(), "key={sk_ant_ABCDEFGH}".into()],
            timeout_secs: 25,
        });
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("unknown placeholder"), "{}", errors[0]);
        assert!(!errors[0].contains("ABCDEFGH"), "{}", errors[0]);
    }

    #[test]
    fn an_unknown_observer_field_is_refused_and_not_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("alpha.toml"),
            "title = \"A\"\nvendor = \"vend\"\nform = \"free\"\n[[pools]]\nid = \"alpha/p\"\n\
             [pools.observer]\nkind = \"none\"\nsk_ant_ABCDEFGH = 1\n",
        )
        .unwrap();
        let error = load_accounts(dir.path()).unwrap_err().to_string();
        assert!(
            error.ends_with("unknown field in a pool's observer"),
            "{error}"
        );
        assert!(!error.contains("ABCDEFGH"), "{error}");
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

    #[test]
    fn rejects_unknown_floor_model() {
        let mut a = account("one");
        a.floors = vec![AccountFloor {
            kind: "planning".into(),
            meter: MeterKind::Week,
            min_percent: 20.0,
            models: vec!["missing".into()],
        }];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("floor"), "{}", errors[0]);
        assert!(errors[0].contains("missing"), "{}", errors[0]);
    }

    #[test]
    fn rejects_reserve_exceeding_capacity() {
        let mut a = account("one");
        let mut p = pool("one/p");
        p.unit = "slots".into();
        p.capacity = 1.0;
        p.protected_reserve = 25.0;
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("protected_reserve"), "{}", errors[0]);
        assert!(errors[0].contains("capacity"), "{}", errors[0]);

        let mut a = account("one");
        let mut p = pool("one/p");
        p.capacity = 100.0;
        p.protected_reserve = 150.0;
        a.pools = vec![p];
        let errors = validate(&map_of(vec![a])).unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("protected_reserve"), "{}", errors[0]);
        assert!(errors[0].contains("capacity"), "{}", errors[0]);

        let mut a = account("one");
        let mut p = pool("one/p");
        p.capacity = 100.0;
        p.protected_reserve = 100.0;
        a.pools = vec![p];
        assert!(validate(&map_of(vec![a])).unwrap().is_empty());
    }
}
