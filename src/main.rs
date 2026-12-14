//! `chse` — Chase CLI for the piekstra family (conforms to piekstra-cli/1).
//!
//! **Offline-first, and deliberately so.** There is no portal client here:
//! JPMorgan Chase publishes no personal-banking API a customer can self-serve
//! against, and finished eliminating third-party screen scraping in 2022. So
//! this CLI's job is to make the export Chase *does* hand you — CSV activity
//! downloads — into clean, schema-tagged family DTOs. `docs/api.md` records
//! the full reasoning, the research behind it, and the realistic future paths.
//!
//! **Profiles.** A folder of one account's exports is that account's data, so
//! each account is a profile with its own `inbox` (cli-common DESIGN.md §2.5).
//! Every command that reads an inbox needs `--profile <NAME>`: no default, no
//! variable, and a lone profile is never picked.

mod commands;
mod config;
mod dto;
mod format;
mod mcp;
mod parser;
mod profiles;
mod scan;
mod value;

use std::path::PathBuf;

use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use pk_cli_auth::{AuthMethod, AuthStatus};
use pk_cli_config::profile::command::{self as profiles_cmd, ProfilesCommand};
use pk_cli_config::profile::{Pinned, ProfileFlag, StoredProfile};
use pk_cli_config::ConfigStore;
use pk_cli_core::info::{AuthInfo, CliInfo};
use pk_cli_core::{output, CliError, CommonArgs};
use pk_cli_selfupdate::{SelfUpdateArgs, Updater};

use commands::import::{ImportCmd, ScanArgs};
use config::{Config, WHERE_IT_IS};
use mcp::{ChaseTools, ProfileInbox};
use profiles::{Help, Host};

const BIN: &str = "chse";
const REPO: &str = "money-toolbelt/chase-cli";

/// The variable chse 0.2's `mcp` read the folder from. It chose what was read,
/// so it is refused by name, never ignored.
pub const OLD_INBOX_VARIABLE: &str = "CHSE_INBOX";

/// Chase card and bank activity, from Chase's own CSV exports.
#[derive(Parser, Debug)]
#[command(name = BIN, version, about, long_about = None, after_help = WHERE_IT_IS)]
struct Cli {
    #[command(flatten)]
    common: CommonArgs,

    #[command(flatten)]
    profile: ProfileFlag<Help>,

    /// Override the config file location (SPEC v1 §1.1).
    #[arg(long = "config", global = true, value_name = "PATH")]
    config_path: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Parse and discover Chase CSV exports.
    #[command(subcommand)]
    Import(ImportCmd),
    /// Credential state. This CLI needs none — see `docs/api.md`.
    #[command(subcommand)]
    Auth(AuthCmd),
    /// Settings: each profile's `inbox`. `set` and `unset` need --profile.
    #[command(subcommand, after_help = WHERE_IT_IS)]
    Config(ConfigCmd),
    /// The accounts on this machine, one profile each, each with its own inbox
    /// (profile-list/v1, profile-change/v1). Needs no --profile. `remove`
    /// forgets the profile's inbox setting and never touches the folder.
    #[command(subcommand, after_help = WHERE_IT_IS)]
    Profiles(ProfilesCommand),
    /// Serve read-only tools over one profile's Chase CSV exports to Claude over MCP.
    ///
    /// For Claude Code (`claude mcp add chase -- chse mcp --profile <NAME>`), Claude
    /// Desktop and any MCP client. With --http, on 127.0.0.1 behind a bearer token, for
    /// your own Cloudflare Worker (see README). The tools read only the inbox of the
    /// profile given with --profile, and no argument can name a path. Without
    /// --profile it does not start (exit 2, listing the profiles); --list-tools
    /// and --new-token need none.
    #[command(after_help = WHERE_IT_IS)]
    Mcp(pk_cli_mcp::McpArgs),
    /// Update to the latest release from GitHub.
    SelfUpdate(SelfUpdateArgs),
    /// Print a shell completion script.
    Completions { shell: Shell },
    /// Machine-readable capability discovery (cli-info/v1).
    Info,
}

#[derive(Subcommand, Debug)]
enum AuthCmd {
    /// Report credential state (auth-status/v1). Always `required: false`.
    Status,
}

#[derive(Subcommand, Debug)]
enum ConfigCmd {
    /// Print the resolved config file path.
    Path,
    /// Show the config file: the profiles, each with its `inbox`, and the
    /// top-level `inbox` that chse 0.2 used, which only the profile that
    /// adopted it reads.
    Show,
    /// Set the profile's key (`config set inbox <FOLDER> --profile <NAME>`).
    Set { key: String, value: String },
    /// Remove the profile's key. The folder is not touched.
    Unset { key: String },
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(&cli) {
        std::process::exit(output::fail(&e, cli.common.json));
    }
}

fn store(cli: &Cli) -> ConfigStore {
    config::store(cli.config_path.as_deref())
}

/// The profile `--profile` names, with the config it was read from: the first
/// thing every command that reads an inbox does. Without the flag, exit 2
/// listing the profiles; a lone profile is not picked.
fn profile(cli: &Cli) -> Result<(Config, StoredProfile), CliError> {
    let cfg: Config = store(cli).load()?;
    let name = cli.profile.require(&cfg.profiles, BIN)?;
    let stored = cfg.profiles.stored(&name)?;
    Ok((cfg, stored))
}

/// `CHSE_INBOX` chose the folder `mcp` read before 0.3. It is not read: a
/// variable that picks what is read is refused, never ignored, so a server
/// started with it learns why at once (exit 2) instead of reading another
/// folder.
fn refuse_old_inbox_variable() -> Result<(), CliError> {
    match std::env::var_os(OLD_INBOX_VARIABLE) {
        Some(_) => Err(CliError::Usage(format!(
            "{OLD_INBOX_VARIABLE} is no longer read: the folder is the inbox of the profile \
             given with --profile"
        ))
        .with_remedy(format!(
            "unset {OLD_INBOX_VARIABLE}, set the folder with `{BIN} config set inbox <FOLDER> \
             --profile <NAME>` and start `{BIN} mcp --profile <NAME>`"
        ))),
        None => Ok(()),
    }
}

/// A read of what the caller names (`import csv`, `import inspect`,
/// `import scan <DIR>`): it reads no inbox and nothing kept, so it works
/// without --profile. A `--profile` given is still checked against the
/// configured ones (a read of the config, nothing written), so a wrong name
/// never passes in silence; without one, the config is not touched.
fn own_input(cli: &Cli) -> Result<(), CliError> {
    match cli.profile.profile {
        Some(_) => profile(cli).map(drop),
        None => Ok(()),
    }
}

/// Whether `command` reads only what the caller names.
fn reads_own_input(command: &Command) -> bool {
    matches!(
        command,
        Command::Import(
            ImportCmd::Csv(_)
                | ImportCmd::Inspect { .. }
                | ImportCmd::Scan(ScanArgs { dir: Some(_), .. })
        )
    )
}

/// The command a `--profile` given to it would be ignored by, if any.
fn takes_no_profile(command: &Command) -> Option<&'static str> {
    match command {
        Command::Auth(_) => Some("auth status"),
        Command::Config(ConfigCmd::Path) => Some("config path"),
        Command::Config(ConfigCmd::Show) => Some("config show"),
        Command::Profiles(_) => Some("profiles"),
        Command::SelfUpdate(_) => Some("self-update"),
        Command::Completions { .. } => Some("completions"),
        Command::Info => Some("info"),
        _ => None,
    }
}

fn run(cli: &Cli) -> Result<(), CliError> {
    // A command that acts on no profile takes no --profile: given there, it
    // would read as if it chose something.
    if let (Some(_), Some(command)) = (&cli.profile.profile, takes_no_profile(&cli.command)) {
        return Err(CliError::Usage(format!(
            "`{BIN} {command}` acts on no profile, so it takes no --profile"
        )));
    }
    let common = &cli.common;
    match &cli.command {
        // The profile is pinned at the start and read again on each call, so a
        // later `config set` applies and a malformed file is one call's error
        // rather than no server. Listing the tools reads nothing.
        Command::Mcp(args) => {
            refuse_old_inbox_variable()?;
            let config = store(cli);
            // A server reads an account's inbox, so it needs --profile at the
            // start: without one, exit 2 listing the profiles, before anything
            // is served. Listing the tools and making the `--http` bearer
            // token read no inbox and need none. A profile given is pinned and
            // checked on each call, so one added later is found.
            if cli.profile.profile.is_none() && !args.list_tools && !args.new_token {
                let profiles = config.load::<Config>()?.profiles;
                cli.profile.require(&profiles, BIN)?;
            }
            let pinned = Pinned::at_start(cli.profile.profile.as_deref(), || {
                Ok(config.load::<Config>()?.profiles)
            });
            pk_cli_mcp::run(args, ChaseTools::new(ProfileInbox::new(config, pinned)))
        }
        Command::Import(cmd) => {
            if reads_own_input(&cli.command) {
                own_input(cli)?;
            }
            let inbox = || -> Result<(StoredProfile, Option<String>), CliError> {
                let (cfg, stored) = profile(cli)?;
                let inbox = cfg.inbox(&stored)?;
                Ok((stored, inbox))
            };
            commands::import::run(cmd, &inbox, common)
        }
        Command::Auth(AuthCmd::Status) => {
            // `required: false` + `method: none` is the spec's credential-free
            // shape (SPEC §1.2). `authenticated: true` because there is
            // nothing to log in to; which inbox is read is `--profile`'s.
            AuthStatus::new(false, true, AuthMethod::None).emit(common.json);
            Ok(())
        }
        Command::Config(cmd) => config_cmd(cli, cmd),
        Command::Profiles(cmd) => {
            let config = store(cli);
            profiles_cmd::run(cmd, &Host { config: &config }, common)
        }
        Command::SelfUpdate(args) => Updater {
            repo: REPO.into(),
            binary: BIN.into(),
            target: env!("BUILD_TARGET").into(),
            current: env!("CARGO_PKG_VERSION").into(),
        }
        .run_noting(
            args,
            common.json,
            common.quiet,
            &pk_cli_mcp::restart_note(BIN),
        ),
        Command::Completions { shell } => {
            clap_complete::generate(*shell, &mut Cli::command(), BIN, &mut std::io::stdout());
            Ok(())
        }
        Command::Info => {
            let info = CliInfo::new(
                BIN,
                env!("CARGO_PKG_VERSION"),
                &format!("https://github.com/{REPO}"),
                AuthInfo {
                    required: false,
                    method: "none".into(),
                    login_hint: None,
                },
                &["import", "mcp", "profiles"],
            );
            output::json(&serde_json::to_value(&info).unwrap());
            Ok(())
        }
    }
}

fn config_cmd(cli: &Cli, cmd: &ConfigCmd) -> Result<(), CliError> {
    let store = store(cli);
    let set = |key: &str, value: Option<&str>| -> Result<(), CliError> {
        config::check_key(key)?;
        let (_, stored) = profile(cli)?;
        store.update(|cfg: &mut Config| {
            let now = cfg.profiles.holder(&stored)?;
            cfg.set(&now, &stored, key, value)?;
            // A setting of a profile taken out of the config goes from the copy
            // kept of it too; for the adopter the whole copy goes.
            if value.is_none() {
                store.forget_in_copy(&stored)?;
            }
            Ok(())
        })
    };
    match cmd {
        ConfigCmd::Path => {
            println!("{}", store.path()?.display());
            Ok(())
        }
        ConfigCmd::Show => {
            let cfg: Config = store.load()?;
            let v = serde_json::to_value(&cfg).unwrap_or_default();
            if cli.common.json {
                output::json(&v);
            } else {
                output::render(&v);
            }
            Ok(())
        }
        ConfigCmd::Set { key, value } => set(key, Some(value)),
        ConfigCmd::Unset { key } => set(key, None),
    }
}
