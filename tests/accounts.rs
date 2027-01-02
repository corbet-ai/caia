//! Integration tests over the shipped declarations in `accounts/`.
//!
//! Expected values are literals in this file (the values obtained by parsing the same file
//! contents from the source tree); no other repository is read at test time.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use caia::{
    Account, BillingForm, ObserverConfig, ObserverKind, PoolDecl, Zone, load_accounts,
    load_accounts_strict, validate_accounts,
};

fn accounts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("accounts")
}

fn observer(kind: ObserverKind) -> ObserverConfig {
    ObserverConfig {
        kind,
        provider: None,
        group: None,
        argv: vec![],
        timeout_secs: 25,
    }
}

fn pool(id: &str) -> PoolDecl {
    PoolDecl {
        id: id.into(),
        quota_groups: vec![],
        unit: "percent".into(),
        capacity: 100.0,
        protected_reserve: 30.0,
        max_age_secs: 900,
        unmetered: false,
        lanes: 1,
        shared_with: vec![],
        observer: Some(ObserverConfig {
            // `caio`'s own, where a file names none.
            timeout_secs: 300,
            ..observer(ObserverKind::None)
        }),
        retry_after_secs: None,
        as_of: None,
        source: None,
    }
}

fn expected() -> BTreeMap<String, Account> {
    let mut out: BTreeMap<String, Account> = BTreeMap::new();

    let mut claude_example_pool = pool("example-claude/session");
    claude_example_pool.observer = Some(ObserverConfig {
        provider: Some("claude".into()),
        kind: ObserverKind::Codexbar,
        ..observer(ObserverKind::Codexbar)
    });
    out.insert(
        "example-claude".into(),
        Account {
            name: "example-claude".into(),
            title: "Claude Code (example account)".into(),
            vendor: "anthropic".into(),
            form: BillingForm::Subscription,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public, Zone::Private],
            enabled_access: vec!["claude-cli".into(), "claude-completion".into()],
            models_allow: vec![],
            notes: "Example subscription with a protected reserve.".into(),
            review_only: false,
            pools: vec![claude_example_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut second_pool = pool("example-claude-second/session");
    second_pool.protected_reserve = 25.0;
    out.insert(
        "example-claude-second".into(),
        Account {
            name: "example-claude-second".into(),
            title: "Claude Code (second example account)".into(),
            vendor: "anthropic".into(),
            form: BillingForm::Subscription,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public, Zone::Private],
            enabled_access: vec!["claude-remote-ssh".into()],
            models_allow: vec![],
            notes: "Second example account on another host, started over ssh (see h/cards/claude-remote.toml).".into(),
            review_only: false,
            pools: vec![second_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut codex_pool = pool("example-openai/session");
    codex_pool.protected_reserve = 25.0;
    codex_pool.observer = Some(ObserverConfig {
        provider: Some("codex".into()),
        kind: ObserverKind::Codexbar,
        ..observer(ObserverKind::Codexbar)
    });
    out.insert(
        "example-openai".into(),
        Account {
            name: "example-openai".into(),
            title: "OpenAI Codex (example account)".into(),
            vendor: "openai".into(),
            form: BillingForm::Subscription,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public, Zone::Private],
            enabled_access: vec!["codex-cli".into()],
            models_allow: vec![],
            notes: "Reviews only.".into(),
            review_only: true,
            pools: vec![codex_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut fla_pool = pool("example-free/fleet");
    fla_pool.protected_reserve = 0.0;
    fla_pool.unmetered = true;
    out.insert(
        "example-free".into(),
        Account {
            name: "example-free".into(),
            title: "FreeLLMAPI pool".into(),
            vendor: "freellmapi".into(),
            form: BillingForm::Free,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public],
            enabled_access: vec!["claude-fla".into()],
            models_allow: vec![],
            notes: "Upstream providers see every prompt.".into(),
            review_only: false,
            pools: vec![fla_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut gemini_pool = pool("example-google/gemini-models");
    gemini_pool.quota_groups = vec!["gemini".into()];
    gemini_pool.shared_with = vec!["google-gateway".into()];
    gemini_pool.protected_reserve = 12.0;
    gemini_pool.lanes = 4;
    gemini_pool.observer = Some(ObserverConfig {
        kind: ObserverKind::AgyUsage,
        provider: None,
        group: Some("Gemini Models".into()),
        argv: vec!["agy".into(), "usage".into()],
        timeout_secs: 20,
    });
    let mut claude_pool = pool("example-google/claude-and-gpt");
    claude_pool.quota_groups = vec!["claude-and-gpt".into()];
    claude_pool.protected_reserve = 8.0;
    claude_pool.lanes = 4;
    claude_pool.observer = Some(ObserverConfig {
        kind: ObserverKind::AgyUsage,
        provider: None,
        group: Some("Claude and GPT models".into()),
        argv: vec!["agy".into(), "usage".into()],
        timeout_secs: 20,
    });
    out.insert(
        "example-google".into(),
        Account {
            name: "example-google".into(),
            title: "Google plan (agy)".into(),
            vendor: "google".into(),
            form: BillingForm::Subscription,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public, Zone::Private],
            enabled_access: vec!["agy-cli".into()],
            models_allow: vec![],
            notes: "One account exposing two separate quota pools read by `agy usage`.".into(),
            review_only: false,
            pools: vec![gemini_pool, claude_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut gateway_pool = pool("google-gateway/plan");
    gateway_pool.quota_groups = vec!["gemini".into()];
    gateway_pool.protected_reserve = 12.0;
    gateway_pool.lanes = 4;
    gateway_pool.observer = Some(ObserverConfig {
        kind: ObserverKind::AgyUsage,
        provider: None,
        group: Some("Gemini Models".into()),
        argv: vec!["agy".into(), "usage".into()],
        timeout_secs: 20,
    });
    out.insert(
        "google-gateway".into(),
        Account {
            name: "google-gateway".into(),
            title: "Google through OpenCode".into(),
            vendor: "google-gateway".into(),
            form: BillingForm::Subscription,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public, Zone::Private],
            enabled_access: vec!["opencode-gateway".into()],
            models_allow: vec![],
            notes: "Shares the Gemini models meter with the Google plan through shared_with there."
                .into(),
            review_only: false,
            pools: vec![gateway_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut local_pool = pool("example-local/gpu");
    local_pool.unit = "slots".into();
    local_pool.capacity = 1.0;
    local_pool.protected_reserve = 0.0;
    local_pool.unmetered = true;
    out.insert(
        "example-local".into(),
        Account {
            name: "example-local".into(),
            title: "Local GPU runtime".into(),
            vendor: "local".into(),
            form: BillingForm::Free,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public, Zone::Private, Zone::Confidential],
            enabled_access: vec!["local-openai".into()],
            models_allow: vec![],
            notes: "Runs on local hardware; nothing leaves the machine.".into(),
            review_only: false,
            pools: vec![local_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    let mut go_pool = pool("example-metered/plan");
    go_pool.protected_reserve = 0.0;
    go_pool.lanes = 4;
    go_pool.observer = Some(ObserverConfig {
        provider: Some("opencodego".into()),
        kind: ObserverKind::Codexbar,
        ..observer(ObserverKind::Codexbar)
    });
    out.insert(
        "example-metered".into(),
        Account {
            name: "example-metered".into(),
            title: "OpenCode Go (pay per use)".into(),
            vendor: "opencode-go".into(),
            form: BillingForm::Metered,
            key_id: None,
            serves: None,
            off: None,
            as_of: None,
            source: None,
            zones: vec![Zone::Public],
            enabled_access: vec!["claude-go".into()],
            models_allow: vec![],
            notes: "Restricted to the public zone.".into(),
            review_only: false,
            pools: vec![go_pool],
            retry_after_secs: None,
            floors: vec![],
        },
    );

    out
}

fn fixtures() -> (
    BTreeMap<String, HashSet<String>>,
    BTreeMap<String, HashSet<String>>,
) {
    let sets: [(&str, &[&str], &[&str]); 7] = [
        (
            "anthropic",
            &["claude-cli", "claude-remote-ssh", "claude-completion"],
            &["haiku", "sonnet", "opus"],
        ),
        ("freellmapi", &["claude-fla"], &["auto"]),
        ("google-gateway", &["opencode-gateway"], &["gemini-4-neon"]),
        ("google", &["agy-cli"], &["gemini-4-neon-xhigh"]),
        ("local", &["local-openai"], &["local-default"]),
        ("openai", &["codex-cli"], &["gpt-6.3-astra"]),
        ("opencode-go", &["claude-go"], &["deepseek-v4.1-flash"]),
    ];
    let mut access = BTreeMap::new();
    let mut models = BTreeMap::new();
    for (vendor, a, m) in sets {
        access.insert(
            vendor.to_owned(),
            a.iter().map(|s| (*s).to_owned()).collect(),
        );
        models.insert(
            vendor.to_owned(),
            m.iter().map(|s| (*s).to_owned()).collect(),
        );
    }
    (access, models)
}

#[test]
fn shipped_accounts_parse_to_expected_literals() {
    let loaded = load_accounts(&accounts_dir()).unwrap();
    assert_eq!(loaded.len(), 8);
    assert_eq!(loaded, expected());
}

#[test]
fn shipped_accounts_round_trip_through_toml() {
    let loaded = load_accounts(&accounts_dir()).unwrap();
    for (name, account) in &loaded {
        let text = toml::to_string(account).unwrap();
        let mut reparsed: Account = toml::from_str(&text).unwrap();
        reparsed.name = name.clone();
        assert_eq!(&reparsed, account, "round-trip mismatch for {name}");
    }
}

#[test]
fn shipped_accounts_validate_against_fixture_vendors() {
    let loaded = load_accounts(&accounts_dir()).unwrap();
    let (access, models) = fixtures();
    assert!(validate_accounts(&loaded, &access, &models, &HashSet::new()).is_empty());
}

#[test]
fn validate_accounts_collects_all_errors_in_account_order() {
    let mut alpha_pool = pool("dup/p");
    alpha_pool.protected_reserve = 0.0;
    let alpha = Account {
        name: "alpha".into(),
        title: "Alpha".into(),
        vendor: "vend".into(),
        form: BillingForm::Free,
        key_id: None,
        serves: None,
        off: None,
        as_of: None,
        source: None,
        zones: vec![],
        enabled_access: vec!["missing".into()],
        models_allow: vec![],
        notes: String::new(),
        review_only: false,
        pools: vec![alpha_pool],
        retry_after_secs: None,
        floors: vec![],
    };

    let mut beta_pool = pool("dup/p");
    beta_pool.protected_reserve = 0.0;
    beta_pool.max_age_secs = 0;
    let beta = Account {
        name: "beta".into(),
        title: "Beta".into(),
        vendor: "vend".into(),
        form: BillingForm::Free,
        key_id: None,
        serves: None,
        off: None,
        as_of: None,
        source: None,
        zones: vec![],
        enabled_access: vec!["acc1".into()],
        models_allow: vec![],
        notes: String::new(),
        review_only: false,
        pools: vec![beta_pool],
        retry_after_secs: None,
        floors: vec![],
    };

    let mut accounts = BTreeMap::new();
    accounts.insert(beta.name.clone(), beta);
    accounts.insert(alpha.name.clone(), alpha);

    let mut access = BTreeMap::new();
    access.insert("vend".to_owned(), HashSet::from(["acc1".to_owned()]));
    let mut models = BTreeMap::new();
    models.insert("vend".to_owned(), HashSet::from(["m1".to_owned()]));

    let errors = validate_accounts(&accounts, &access, &models, &HashSet::new());
    assert_eq!(
        errors,
        vec![
            "account alpha: enabled_access \"missing\" not declared on vendor vend".to_owned(),
            "duplicate pool id \"dup/p\" across accounts".to_owned(),
            "account beta: pool dup/p has max_age_secs = 0 (must be > 0)".to_owned(),
        ]
    );
}

#[test]
fn brief_via_reexported_at_crate_root() {
    let via: caia::BriefVia = caia::BriefVia::Stdin;
    caia::validate_argv_template(&["tool".into(), "{model}".into()], via, "ctx").unwrap();
    let via_file: caia::BriefVia = caia::BriefVia::FileArg;
    caia::validate_argv_template(&["tool".into(), "{brief_file}".into()], via_file, "ctx").unwrap();
}

/// `caiz`'s zone is read from its name only; a local copy took `{ public = {} }` too.
#[test]
fn a_zone_written_as_a_table_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let body = "title = \"t\"\nvendor = \"v\"\nform = \"free\"\nzones = [{ public = {} }]\n";
    std::fs::write(dir.path().join("a.toml"), body).unwrap();
    assert!(load_accounts(dir.path()).is_err());
}

/// A secret pasted where it does not belong must not come back out in the error.
#[test]
fn a_parse_error_and_a_bad_key_id_never_repeat_the_value() {
    let secret = "sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdef";
    let head = "title = \"t\"\nvendor = \"v\"\nform = \"free\"\n";
    for line in [
        format!("key_id = \"{secret}\""),
        format!("retry_after_secs = \"{secret}\""),
        format!("zones = [\"{secret}\"]"),
        format!("review_only = \"{secret}\""),
        format!("notes = \"{secret}"),
        format!("api_key = \"{secret}\""),
        // As the name of a field.
        format!("{secret} = \"x\""),
        format!("\"{secret}\" = \"x\""),
        format!("\"x`, expected {secret}\" = 1"),
        format!("[{secret}]"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.toml"), format!("{head}{line}\n")).unwrap();
        let shown = format!("{:#}", load_accounts_strict(dir.path()).expect_err(&line));
        assert!(!shown.contains("ABCDEFGH"), "{shown}");
        assert!(shown.contains("a.toml"), "{shown}");
    }
}

/// An added field holds no reader up; the one who keeps the files is told of it, and a right
/// nobody can hold to refuses the file for everybody.
#[test]
fn an_unknown_field_is_passed_over_by_a_reader_and_refused_by_the_owner() {
    let load = |line: &str| {
        let dir = tempfile::tempdir().unwrap();
        let head = "title = \"t\"\nvendor = \"v\"\nform = \"free\"\n";
        std::fs::write(dir.path().join("a.toml"), format!("{head}{line}\n")).unwrap();
        (load_accounts(dir.path()), load_accounts_strict(dir.path()))
    };
    for line in [
        "added = 1",
        "[[pools]]\nid = \"a/p\"\nadded = 1",
        "[[pools]]\nid = \"a/p\"\n[pools.observer]\nkind = \"none\"\nadded = 1",
    ] {
        let (reader, owner) = load(line);
        assert!(reader.is_ok(), "{line}: {:?}", reader.err());
        assert!(owner.is_err(), "{line}");
    }
    for line in ["zones_extra = []", "added = { deny = [1] }", "schema = 2"] {
        let (reader, owner) = load(line);
        assert!(reader.is_err() && owner.is_err(), "{line}");
    }
    let (newer, _) = load("schema = 2");
    assert!(format!("{:#}", newer.unwrap_err()).contains("newer than 1"));
}

#[test]
fn a_reset_time_or_plan_size_is_dated_by_its_pool_or_its_account() {
    let dated = "as_of = \"2026-12-22\"\nsource = \"https://example.invalid/plan\"\n";
    let load = |account: &str, pool: &str| {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "title = \"t\"\nvendor = \"v\"\nform = \"free\"\n{account}[[pools]]\nid = \"a/p\"\nunit = \"tokens\"\ncapacity = 5\nretry_after_secs = 60\n{pool}"
        );
        std::fs::write(dir.path().join("a.toml"), body).unwrap();
        load_accounts(dir.path())
    };
    let blank = "as_of = \"2026-12-22\"\nsource = \" \"\n";
    for (account, pool, undated) in [("", "", 2), (dated, "", 0), ("", dated, 0), ("", blank, 2)] {
        assert_eq!(
            load(account, pool).unwrap()["a"].undated(),
            undated,
            "{account}{pool}"
        );
    }
    assert!(load("as_of = \"yesterday\"\n", "").is_err());
}

#[test]
fn an_account_is_off_with_a_day_and_a_reason() {
    let load = |line: &str| {
        let dir = tempfile::tempdir().unwrap();
        let body = format!("title = \"t\"\nvendor = \"v\"\nform = \"free\"\n{line}\n");
        std::fs::write(dir.path().join("a.toml"), body).unwrap();
        load_accounts(dir.path())
    };
    assert!(load("").unwrap()["a"].off.is_none());
    let off = load("off = { since = \"2026-12-22\", reason = \"r\" }").unwrap();
    assert_eq!(off["a"].off.as_ref().unwrap().reason, "r");
    for bad in [
        "off = true",
        "off = { since = \"today\", reason = \"r\" }",
        "off = { since = \"2026-12-22\", reason = \" \" }",
        "off = { since = \"2026-12-22\" }",
    ] {
        assert!(load(bad).is_err(), "{bad}");
    }
}

#[test]
fn serves_names_persons_and_organisations_and_nothing_else() {
    let load = |line: &str| {
        let dir = tempfile::tempdir().unwrap();
        let body = format!("title = \"t\"\nvendor = \"v\"\nform = \"free\"\n{line}\n");
        std::fs::write(dir.path().join("a.toml"), body).unwrap();
        load_accounts(dir.path())
    };
    assert!(load("").unwrap()["a"].serves.is_none());
    let both = load("serves = [\"ada@git.example.org\", \"git.example.org/acme\"]").unwrap();
    assert_eq!(both["a"].serves.as_ref().unwrap().len(), 2);
    assert!(load("serves = [\"renovate[bot]@git.example.org\"]").is_ok());
    for bad in [
        "serves = [\"[bot]@git.example.org\"]",
        "serves = [\"ada[bot][bot]@git.example.org\"]",
        "serves = [\"ada[Bot]@git.example.org\"]",
        "serves = [\"git.example.org/acme[bot]\"]",
        "serves = [\"ada.@git.example.org\"]",
        "serves = [\"ada@-git.example.org\"]",
        "serves = []",
        "serves = \"ada@git.example.org\"",
        "serves = [\"ada\"]",
        "serves = [\"Ada@git.example.org\"]",
        "serves = [\"ada@localhost\"]",
        "serves = [\"acme/widget\"]",
        "serves = [\"git.example.org/acme/widget\"]",
        "serves = [\"ada@git.example.org/acme\"]",
        "serves = [\"git.example.org/\"]",
        "serves = [\"ada@git.example.org\", \"\"]",
    ] {
        assert!(load(bad).is_err(), "{bad}");
    }
}

#[test]
fn split_as_of_and_source_across_account_and_pool_is_undated() {
    let load = |account: &str, pool: &str| {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "title = \"t\"\nvendor = \"v\"\nform = \"free\"\n{account}[[pools]]\nid = \"a/p\"\nunit = \"tokens\"\ncapacity = 5\nretry_after_secs = 60\n{pool}"
        );
        std::fs::write(dir.path().join("a.toml"), body).unwrap();
        load_accounts(dir.path()).unwrap()
    };
    let only_day = "as_of = \"2026-12-22\"\n";
    let only_src = "source = \"https://example.invalid/plan\"\n";
    let both = "as_of = \"2026-12-22\"\nsource = \"https://example.invalid/plan\"\n";
    for (account, pool) in [(only_day, only_src), (only_src, only_day), (both, only_src)] {
        assert_eq!(load(account, pool)["a"].undated(), 2, "{account}{pool}");
    }
}
