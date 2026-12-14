//! Non-secret settings in `${XDG_CONFIG_HOME:-~/.config}/chse/config.json`
//! (SPEC v1 §1.2), or wherever `--config <PATH>` points.
//!
//! There is nothing secret to keep here — this CLI holds no credential (see
//! `docs/api.md`). What the file holds is the profiles, one for each account,
//! and each one's `inbox`: the folder that account's Chase exports are
//! downloaded into. chse keeps no copy of the files; the folder is the data.
//!
//! The top-level `inbox` is the one chse 0.2 wrote. It is the inbox of the
//! profile that adopted it (`chse profiles adopt <NAME>`), and stays where 0.2
//! reads it, so that release still finds it. No other profile reads it, and
//! nothing reads it without `--profile`.

use pk_cli_config::profile::{ProfileName, Profiles, StoredProfile};
use pk_cli_config::ConfigStore;
use pk_cli_core::CliError;
use serde::{Deserialize, Serialize};

use crate::BIN;

/// The keys `chse config set` knows.
pub const KEYS: &str = "inbox";

/// What `profiles adopt` records as the adopted profile's
/// `legacy_credential`: the top-level `inbox` setting, which that profile
/// reads where it is. It has no `/`, so it is no vault entry and names no
/// storage name.
pub const LEGACY_INBOX: &str = "inbox";

/// Where each profile's inbox is kept, for `--help`.
pub const WHERE_IT_IS: &str = "Each profile's inbox is a setting in chse's config file \
(`chse config path`): `profiles.<NAME>.inbox`, or, for the profile that adopted the inbox chse \
0.2 used, the top-level `inbox`, where 0.2 reads it. chse keeps no copy of the exports; \
`chse profiles remove` clears the setting and leaves the folder and its files alone.";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// The inbox from before profiles: the setting of the profile that adopted
    /// it, and of no other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inbox: Option<String>,

    /// The profiles, one for each account.
    #[serde(default, skip_serializing_if = "Profiles::is_empty")]
    pub profiles: Profiles,
}

/// What the config keeps for one profile.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    /// The folder this account's Chase CSV exports are downloaded into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbox: Option<String>,
}

pub fn store(path: Option<&std::path::Path>) -> ConfigStore {
    ConfigStore::new(BIN).with_override(path)
}

/// Whether `profile` adopted the inbox from before profiles.
pub fn adopted(profile: &StoredProfile) -> bool {
    profile.legacy_credential().is_some()
}

impl Config {
    /// The inbox `profile` reads: for the profile that adopted the inbox from
    /// before profiles the top-level one, else its own. Blank is none.
    pub fn inbox(&self, profile: &StoredProfile) -> Result<Option<String>, CliError> {
        let inbox = if adopted(profile) {
            self.inbox.clone()
        } else {
            self.profiles.settings::<Settings>(profile.name())?.inbox
        };
        Ok(inbox.filter(|d| !d.trim().is_empty()))
    }

    /// Set (`Some`) or remove (`None`) `key` of `profile`, configured as `name`
    /// now. The adopted profile's `inbox` is the top-level one, which chse 0.2
    /// reads too.
    pub fn set(
        &mut self,
        name: &ProfileName,
        profile: &StoredProfile,
        key: &str,
        value: Option<&str>,
    ) -> Result<(), CliError> {
        check_key(key)?;
        let value = value.map(str::to_string);
        let mut own: Settings = self.profiles.settings(name)?;
        if adopted(profile) {
            self.inbox = value;
            own.inbox = None;
        } else {
            own.inbox = value;
        }
        self.profiles.set_settings(name, &own)
    }

    /// The inbox from before profiles, when there is one that no profile has
    /// adopted: what `profiles adopt` names.
    pub fn unadopted_inbox(&self) -> bool {
        self.profiles.legacy_owner().is_none()
            && self.inbox.as_deref().is_some_and(|d| !d.trim().is_empty())
    }
}

/// Exit 2 for a key `chse config set` does not know.
pub fn check_key(key: &str) -> Result<(), CliError> {
    match key {
        "inbox" => Ok(()),
        other => Err(CliError::Usage(format!(
            "unknown config key `{other}` (known: {KEYS})"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(adopt: bool) -> (Config, ProfileName) {
        let mut cfg = Config {
            inbox: Some("/exports/before".into()),
            ..Config::default()
        };
        let name = ProfileName::parse("home").unwrap();
        if adopt {
            cfg.profiles
                .adopt_legacy(name.clone(), LEGACY_INBOX)
                .unwrap();
        } else {
            cfg.profiles.add(name.clone());
        }
        (cfg, name)
    }

    #[test]
    fn only_the_adopted_profile_reads_the_inbox_from_before_profiles() {
        let (cfg, name) = with(true);
        let stored = cfg.profiles.stored(&name).unwrap();
        assert_eq!(
            cfg.inbox(&stored).unwrap().as_deref(),
            Some("/exports/before")
        );
        assert!(!cfg.unadopted_inbox());

        let (cfg, name) = with(false);
        let stored = cfg.profiles.stored(&name).unwrap();
        assert_eq!(cfg.inbox(&stored).unwrap(), None);
        assert!(cfg.unadopted_inbox());
    }

    #[test]
    fn the_adopted_profile_sets_the_top_level_inbox_and_another_its_own() {
        let (mut cfg, name) = with(true);
        let stored = cfg.profiles.stored(&name).unwrap();
        cfg.set(&name, &stored, "inbox", Some("/exports/home"))
            .unwrap();
        assert_eq!(cfg.inbox.as_deref(), Some("/exports/home"));
        assert_eq!(cfg.profiles.legacy_credential(&name), Some(LEGACY_INBOX));
        cfg.set(&name, &stored, "inbox", None).unwrap();
        assert_eq!(cfg.inbox, None);
        assert_eq!(cfg.inbox(&stored).unwrap(), None);

        let (mut cfg, name) = with(false);
        let stored = cfg.profiles.stored(&name).unwrap();
        cfg.set(&name, &stored, "inbox", Some("/exports/work"))
            .unwrap();
        assert_eq!(
            cfg.inbox.as_deref(),
            Some("/exports/before"),
            "not the other account's"
        );
        assert_eq!(
            cfg.inbox(&stored).unwrap().as_deref(),
            Some("/exports/work")
        );
        assert_eq!(
            cfg.profiles.stored(&name).unwrap().storage(),
            stored.storage()
        );
        assert_eq!(
            cfg.set(&name, &stored, "colour", Some("x"))
                .unwrap_err()
                .exit_code(),
            2
        );
    }

    #[test]
    fn a_blank_inbox_is_none() {
        let (mut cfg, name) = with(false);
        let stored = cfg.profiles.stored(&name).unwrap();
        cfg.set(&name, &stored, "inbox", Some("  ")).unwrap();
        assert_eq!(cfg.inbox(&stored).unwrap(), None);
    }
}
