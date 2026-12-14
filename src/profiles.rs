//! `chse profiles`: cli-common's command, with what chse keeps for a profile.
//!
//! chse holds no credential. What it keeps for a profile is one setting, the
//! profile's `inbox`: the folder that account's Chase exports are downloaded
//! into (`crate::config`). It is `profiles.<NAME>.inbox` for a profile added
//! here, and chse 0.2's top-level `inbox` for the profile that adopted it.
//! `profiles adopt` is cli-common's `adopt_legacy` with no hook of its own:
//! [`Host::legacy_credential`] names the top-level `inbox` when it is set, and
//! the adopter reads it where it is.
//!
//! chse keeps nothing outside its config, no file and no vault entry, so there
//! is nothing to move on a rename and nothing left behind under a storage
//! name. The folder and its files are the person's own and are never touched.

use pk_cli_config::profile::command::{update_in, Change, DropEntry, ProfileHost};
use pk_cli_config::profile::leftovers::{Leftover, Leftovers, LeftoversArgs};
use pk_cli_config::profile::{FlagHelp, Profiles, StoredProfile};
use pk_cli_config::ConfigStore;
use pk_cli_core::CliError;

use crate::config::{Config, LEGACY_INBOX};
use crate::BIN;

/// The help of `--profile`: chse signs nothing in, so what gives a profile
/// its data is the inbox setting.
pub struct Help;

impl FlagHelp for Help {
    const ABOUT: &'static str = "The profile (one account's folder of Chase CSV exports) this \
                                 command reads. Required by `import scan` without a folder, \
                                 `config set|unset` and `mcp`; there is no default.";
    const SIGN_IN: &'static str = "config set inbox <FOLDER> --profile <NAME>";
}

/// The `profiles` command's view of chse.
pub struct Host<'a> {
    pub config: &'a ConfigStore,
}

impl ProfileHost for Host<'_> {
    type Help = Help;

    fn bin(&self) -> &str {
        BIN
    }

    fn load(&self) -> Result<Profiles, CliError> {
        Ok(self.config.load::<Config>()?.profiles)
    }

    fn save(&self, profiles: &Profiles) -> Result<(), CliError> {
        self.update(&mut |now| {
            *now = profiles.clone();
            Ok(())
        })
    }

    fn update(&self, change: Change<'_>) -> Result<(), CliError> {
        update_in(self.config, |cfg: &mut Config| &mut cfg.profiles, change)
    }

    /// A profile's own inbox goes with its config entry. For the adopter, the
    /// top-level `inbox` is cleared first, then the entry dropped, then the
    /// top-level `inbox` cleared again while no profile has adopted it: a
    /// `config set inbox` of the adopter that ran in between may have written
    /// it, and none can after. Each step is one locked write and what is gone
    /// already is no error, so the same command finishes a stopped removal.
    /// The folder itself is never touched.
    fn remove_data(&self, gone: &StoredProfile, drop_entry: DropEntry<'_>) -> Result<(), CliError> {
        if gone.legacy_credential().is_none() {
            return drop_entry();
        }
        self.config.update(|cfg: &mut Config| {
            if cfg.profiles.holder(gone).is_ok() {
                cfg.inbox = None;
            }
            Ok(())
        })?;
        drop_entry()?;
        self.config
            .update(|cfg: &mut Config| {
                if cfg.profiles.legacy_owner().is_none() {
                    cfg.inbox = None;
                }
                Ok(())
            })
            .map_err(|e| {
                e.with_remedy(format!(
                    "the profile is removed; `{BIN} config show` shows whether the top-level \
                     `inbox` is still set"
                ))
            })
    }

    /// chse keeps nothing under a storage name: a profile's inbox is a setting
    /// in its config entry, and goes with it. There is nothing to list.
    fn leftovers(&self, _: &LeftoversArgs, _: &mut Leftovers) -> Result<(), CliError> {
        Ok(())
    }

    /// Never reached: [`Host::leftovers`] names nothing.
    fn remove_leftover(&self, _: &Leftover) -> Result<(), CliError> {
        Ok(())
    }

    /// chse 0.2's top-level `inbox`, when it is set and no profile has adopted
    /// it: [`LEGACY_INBOX`].
    fn legacy_credential(&self) -> Result<Option<String>, CliError> {
        let cfg: Config = self.config.load()?;
        Ok(cfg.unadopted_inbox().then(|| LEGACY_INBOX.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pk_cli_config::profile::command::{run, ProfilesCommand};
    use pk_cli_config::profile::ProfileName;
    use pk_cli_core::CommonArgs;

    struct World {
        _tmp: tempfile::TempDir,
        path: std::path::PathBuf,
        config: ConfigStore,
    }

    impl World {
        fn new() -> World {
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join("config.json");
            World {
                config: ConfigStore::new(BIN)
                    .with_override(Some(path.clone()))
                    .with_lock_dir(tmp.path()),
                path,
                _tmp: tmp,
            }
        }

        fn host(&self) -> Host<'_> {
            Host {
                config: &self.config,
            }
        }

        fn run(&self, cmd: ProfilesCommand) -> Result<(), CliError> {
            let common = CommonArgs {
                json: true,
                quiet: true,
                ..CommonArgs::default()
            };
            run(&cmd, &self.host(), &common)
        }

        fn cfg(&self) -> Config {
            self.config.load().unwrap()
        }

        fn stored(&self, name: &str) -> StoredProfile {
            self.cfg()
                .profiles
                .stored(&ProfileName::parse(name).unwrap())
                .unwrap()
        }

        fn inbox(&self, name: &str) -> Option<String> {
            self.cfg().inbox(&self.stored(name)).unwrap()
        }

        fn set(&self, name: &str, value: Option<&str>) {
            let stored = self.stored(name);
            self.config
                .update(|cfg: &mut Config| {
                    let now = cfg.profiles.holder(&stored)?;
                    cfg.set(&now, &stored, "inbox", value)
                })
                .unwrap();
        }

        /// What chse 0.2 left: a top-level inbox.
        fn before_profiles(&self) {
            std::fs::write(&self.path, r#"{"inbox":"/exports/before"}"#).unwrap();
        }

        fn add(&self, name: &str) {
            self.run(ProfilesCommand::Add { name: name.into() })
                .unwrap();
        }

        fn adopt(&self, name: &str) -> Result<(), CliError> {
            self.run(ProfilesCommand::Adopt { name: name.into() })
        }

        fn remove(&self, name: &str) -> Result<(), CliError> {
            self.run(ProfilesCommand::Remove {
                name: name.into(),
                force: true,
            })
        }
    }

    #[test]
    fn adopting_names_0_2s_inbox_where_it_is() {
        let w = World::new();
        w.before_profiles();
        w.adopt("home").unwrap();
        assert_eq!(w.stored("home").legacy_credential(), Some(LEGACY_INBOX));
        assert_eq!(w.inbox("home").as_deref(), Some("/exports/before"));
        assert_eq!(
            w.cfg().inbox.as_deref(),
            Some("/exports/before"),
            "0.2 still finds it"
        );

        // A second adopter, or one under a name in use, is refused.
        w.add("work");
        for name in ["other", "work"] {
            assert_eq!(w.adopt(name).unwrap_err().exit_code(), 2, "{name}");
        }
        assert_eq!(
            w.inbox("work"),
            None,
            "a profile added beside it reads nothing"
        );
    }

    #[test]
    fn with_no_inbox_from_before_there_is_nothing_to_adopt() {
        let w = World::new();
        assert_eq!(w.adopt("home").unwrap_err().exit_code(), 2);
        std::fs::write(&w.path, r#"{"inbox":" "}"#).unwrap();
        assert_eq!(w.adopt("home").unwrap_err().exit_code(), 2, "a blank one");
        assert!(w.cfg().profiles.is_empty());
    }

    #[test]
    fn profiles_keep_their_inboxes_apart_and_a_rename_keeps_it() {
        let w = World::new();
        w.add("home");
        w.add("work");
        w.set("home", Some("/exports/home"));
        assert_eq!(w.inbox("work"), None);
        w.set("work", Some("/exports/work"));
        assert_eq!(w.inbox("home").as_deref(), Some("/exports/home"));
        assert_eq!(w.cfg().inbox, None, "no top-level inbox is written");

        w.run(ProfilesCommand::Rename {
            from: "work".into(),
            to: "job".into(),
        })
        .unwrap();
        assert_eq!(w.inbox("job").as_deref(), Some("/exports/work"));
        w.add("work");
        assert_eq!(w.inbox("work"), None, "a new profile of the old name");
    }

    #[test]
    fn removing_a_profile_clears_its_inbox_only() {
        let w = World::new();
        w.before_profiles();
        w.adopt("home").unwrap();
        w.add("work");
        w.set("work", Some("/exports/work"));
        w.remove("work").unwrap();
        assert_eq!(w.inbox("home").as_deref(), Some("/exports/before"));
        w.add("work");
        assert_eq!(w.inbox("work"), None, "nothing of the removed one");
        assert_eq!(w.remove("nobody").unwrap_err().exit_code(), 2);
    }

    #[test]
    fn removing_the_adopter_clears_0_2s_inbox() {
        let w = World::new();
        w.before_profiles();
        w.adopt("home").unwrap();
        w.add("work");
        w.set("work", Some("/exports/work"));
        w.remove("home").unwrap();
        assert_eq!(w.cfg().inbox, None);
        assert_eq!(w.inbox("work").as_deref(), Some("/exports/work"));
        assert_eq!(
            w.adopt("home").unwrap_err().exit_code(),
            2,
            "nothing to adopt"
        );
    }

    /// A removal stopped after the top-level inbox was cleared leaves the
    /// profile listed, and the same command finishes it.
    #[test]
    fn a_removal_runs_again() {
        let w = World::new();
        w.before_profiles();
        w.adopt("home").unwrap();
        w.set("home", None);
        w.remove("home").unwrap();
        assert!(w.cfg().profiles.is_empty());
    }

    #[test]
    fn there_are_never_leftovers() {
        let w = World::new();
        w.add("home");
        let mut found = Leftovers::new(BIN, &w.cfg().profiles).unwrap();
        w.host()
            .leftovers(&LeftoversArgs::default(), &mut found)
            .unwrap();
        assert!(found.list().leftovers.is_empty());
    }
}
