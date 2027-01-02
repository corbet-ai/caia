//! `caia` is letter `a` of `corbet-ai`: accounts and entitlements, form is data.
//!
//! Accounts are declarations in `accounts/` (one `<account>.toml` per account, file stem is the
//! account name). Form is data on the account (`free`, `subscription`, `metered`, `credits`),
//! never a separate letter. Offers are derived by `caim` at runtime, never stored here.

pub mod account;

pub use account::{
    Account, AccountFloor, BillingForm, Off, PoolDecl, load_accounts, load_accounts_strict,
    validate_accounts, validate_keys,
};
pub use caio::{MeterKind, ObserverConfig, ObserverKind};
pub use caiv::{BriefVia, validate_argv_template};
pub use caiz::Zone;
