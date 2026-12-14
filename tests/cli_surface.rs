//! Offline surface tests: the command tree, flags, exit codes, and the JSON
//! output contract (SPEC v1 §1.4/§1.5).
//!
//! No network, no keychain, no real account. Every process gets a scratch
//! `HOME` and `XDG_CONFIG_HOME`, and `CHSE_INBOX` removed, so nothing here can
//! read or clobber the developer's own `chse` config or inbox.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// `chse` with `home` as its HOME and `home/.config` as its config home.
fn chse_in(home: &Path) -> Command {
    chse_at(home, &home.join(".config"))
}

/// `chse` with `home` as its HOME and `xdg` as its XDG_CONFIG_HOME.
fn chse_at(home: &Path, xdg: &Path) -> Command {
    let mut cmd = Command::cargo_bin("chse").unwrap();
    cmd.env_remove("CHSE_INBOX")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", xdg);
    cmd
}

/// `chse` for a command that writes no config: a scratch home no test writes.
fn chse() -> Command {
    let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("surface-empty-home");
    std::fs::create_dir_all(&home).unwrap();
    chse_in(&home)
}

/// A home of the test's own, for commands that write the config.
struct Home {
    dir: tempfile::TempDir,
    /// An XDG_CONFIG_HOME other than `$HOME/.config`, set for chse and for the
    /// README's blocks alike.
    xdg: Option<PathBuf>,
}

impl Home {
    fn new() -> Home {
        Home {
            dir: tempfile::tempdir().unwrap(),
            xdg: None,
        }
    }

    /// A home whose XDG_CONFIG_HOME is a folder of its own, not `~/.config`.
    fn with_xdg() -> Home {
        let mut home = Home::new();
        home.xdg = Some(home.dir.path().join("elsewhere").join("config"));
        home
    }

    fn config_home(&self) -> PathBuf {
        self.xdg
            .clone()
            .unwrap_or_else(|| self.dir.path().join(".config"))
    }

    fn chse(&self) -> Command {
        chse_at(self.dir.path(), &self.config_home())
    }

    fn config_dir(&self) -> PathBuf {
        self.config_home().join("chse")
    }

    /// What chse 0.2 left: a config with a top-level inbox.
    fn before_profiles(&self, inbox: &Path) {
        std::fs::create_dir_all(self.config_dir()).unwrap();
        std::fs::write(
            self.config_dir().join("config.json"),
            serde_json::json!({ "inbox": inbox }).to_string(),
        )
        .unwrap();
    }

    fn ok(&self, args: &[&str]) -> Value {
        json_of(self.chse().arg("--json").args(args))
    }

    fn fails(&self, args: &[&str], code: i32) -> Value {
        let out = self.chse().arg("--json").args(args).assert().code(code);
        serde_json::from_slice(&out.get_output().stdout).expect("one JSON error document")
    }

    fn config(&self) -> Value {
        self.ok(&["config", "show"])
    }
}

/// Run and parse stdout as exactly one JSON document.
fn json_of(cmd: &mut Command) -> Value {
    let out = cmd.assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    serde_json::from_str(&stdout).expect("stdout is exactly one JSON document")
}

// ---------------------------------------------------------------------------
// Standard surface
// ---------------------------------------------------------------------------

#[test]
fn help_lists_the_standard_surface() {
    chse()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("import"))
        .stdout(predicate::str::contains("auth"))
        .stdout(predicate::str::contains("config"))
        .stdout(predicate::str::contains("self-update"))
        .stdout(predicate::str::contains("completions"))
        .stdout(predicate::str::contains("info"));
}

/// Every subcommand's `--help` must render. This is what catches a subcommand
/// flag colliding with a global like `-q` or `-v`, which otherwise only shows
/// up at runtime.
#[test]
fn every_subcommand_help_renders() {
    for args in [
        vec!["import", "--help"],
        vec!["import", "csv", "--help"],
        vec!["import", "scan", "--help"],
        vec!["import", "inspect", "--help"],
        vec!["auth", "--help"],
        vec!["auth", "status", "--help"],
        vec!["config", "--help"],
        vec!["config", "set", "--help"],
        vec!["self-update", "--help"],
        vec!["completions", "--help"],
        vec!["info", "--help"],
    ] {
        chse()
            .args(&args)
            .assert()
            .success()
            .stdout(predicate::str::is_empty().not());
    }
}

#[test]
fn version_prints() {
    chse()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("chse"));
}

#[test]
fn info_emits_cli_info_v1_declaring_no_auth() {
    let v = json_of(chse().arg("info"));
    assert_eq!(v["schema"], "cli-info/v1");
    assert_eq!(v["name"], "chse");
    assert_eq!(v["spec"], "piekstra-cli/1");
    assert_eq!(v["repo"], "https://github.com/money-toolbelt/chase-cli");
    // v0 is offline-only: no credential exists to require.
    assert_eq!(v["auth"]["required"], false);
    assert_eq!(v["auth"]["method"], "none");
    let caps: Vec<&str> = v["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert!(caps.contains(&"import"));
}

#[test]
fn auth_status_reports_credential_free_and_works_logged_out() {
    let v = json_of(chse().args(["--json", "auth", "status"]));
    assert_eq!(v["schema"], "auth-status/v1");
    assert_eq!(v["required"], false);
    assert_eq!(v["method"], "none");
    // Nothing to log into, so every command is usable now.
    assert_eq!(v["authenticated"], true);
}

#[test]
fn completions_render_for_each_shell() {
    for shell in ["bash", "zsh", "fish"] {
        chse()
            .args(["completions", shell])
            .assert()
            .success()
            .stdout(predicate::str::contains("chse"));
    }
}

#[test]
fn no_color_in_the_environment_never_fails_a_command() {
    // Any non-empty NO_COLOR disables color, per no-color.org. Read as a
    // boolean flag, NO_COLOR=1 was a usage error on every command.
    for v in ["1", "true", "0", ""] {
        chse()
            .env("NO_COLOR", v)
            .args(["completions", "bash"])
            .assert()
            .success();
    }
}

#[test]
fn config_roundtrips_a_profiles_inbox_through_an_explicit_path() {
    let home = Home::new();
    let path = home.dir.path().join("explicit-config.json");
    let at = path.to_str().unwrap();
    home.ok(&["--config", at, "profiles", "add", "home"]);
    home.chse()
        .args(["--config", at, "config", "set", "inbox", "/exports/home"])
        .args(["--profile", "home"])
        .assert()
        .success();
    let v = home.ok(&["--config", at, "config", "show"]);
    assert_eq!(v["profiles"]["home"]["inbox"], "/exports/home");
    assert!(v.get("inbox").is_none(), "no top-level inbox: {v}");

    home.chse()
        .args([
            "--config",
            at,
            "config",
            "unset",
            "inbox",
            "--profile",
            "home",
        ])
        .assert()
        .success();
    let v = home.ok(&["--config", at, "config", "show"]);
    assert!(v["profiles"]["home"].get("inbox").is_none(), "{v}");
    assert!(
        !home.config_dir().join("config.json").exists(),
        "only --config was written"
    );
}

// ---------------------------------------------------------------------------
// Exit codes and the JSON error DTO
// ---------------------------------------------------------------------------

#[test]
fn unknown_config_key_exits_2_with_a_json_error_dto() {
    // Checked before the profile, so it is the key that is named.
    let out = chse()
        .args(["--json", "config", "set", "bogus", "x"])
        .assert()
        .code(2);
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).expect("error DTO is one JSON document");
    assert_eq!(v["error"]["code"], "usage");
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("unknown config key"));
}

#[test]
fn a_missing_file_exits_4_not_found() {
    let out = chse()
        .args(["--json", "import", "csv", "/nonexistent/activity.csv"])
        .assert()
        .code(4);
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["error"]["code"], "not_found");
}

#[test]
fn a_foreign_csv_exits_5_upstream_naming_the_expected_headers() {
    let out = chse()
        .args(["--json", "import", "csv"])
        .arg(fixture("not-chase.csv"))
        .assert()
        .code(5);
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["error"]["code"], "upstream");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("not a recognized Chase CSV export"));
    assert!(
        msg.contains("Transaction Date"),
        "message should say what it wanted"
    );
}

#[test]
fn strict_turns_skipped_rows_into_an_upstream_failure() {
    // Without --strict the file imports, warning on stderr.
    chse()
        .args(["import", "csv"])
        .arg(fixture("malformed-rows.csv"))
        .assert()
        .success()
        .stderr(predicate::str::contains("skipped 3 unparseable row(s)"));

    let out = chse()
        .args(["--json", "import", "csv"])
        .arg(fixture("malformed-rows.csv"))
        .arg("--strict")
        .assert()
        .code(5);
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["error"]["code"], "upstream");
}

#[test]
fn an_inverted_date_range_is_a_usage_error_before_any_file_is_read() {
    let out = chse()
        .args(["--json", "import", "csv", "/nonexistent/never-read.csv"])
        .args(["--since", "2026-06-30", "--until", "2026-01-01"])
        .assert()
        .code(2); // usage, not not-found: args are validated first
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["error"]["code"], "usage");
}

#[test]
fn a_non_iso_date_flag_is_rejected() {
    chse()
        .args(["import", "csv"])
        .arg(fixture("card-modern.csv"))
        .args(["--since", "07/01/2026"])
        .assert()
        .code(2);
}

#[test]
fn scan_without_a_directory_or_profile_is_a_usage_error_naming_both() {
    let out = chse().args(["--json", "import", "scan"]).assert().code(2);
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["error"]["code"], "usage");
    assert_eq!(v["error"]["reason"], "profile_required");
    let remedy = v["error"]["remedy"].as_str().unwrap();
    assert!(remedy.contains("pass a DIR"), "{remedy}");
    assert!(remedy.contains("--profile <NAME>"), "{remedy}");
}

#[test]
fn scan_of_a_profile_with_no_inbox_names_the_setting() {
    let home = Home::new();
    home.ok(&["profiles", "add", "home"]);
    let v = home.fails(&["import", "scan", "--profile", "home"], 2);
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("chse config set inbox <PATH> --profile home"));
}

#[test]
fn scanning_a_file_instead_of_a_directory_says_which_command_to_use() {
    let out = chse()
        .args(["--json", "import", "scan"])
        .arg(fixture("card-modern.csv"))
        .assert()
        .code(2);
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("import csv"));
}

// ---------------------------------------------------------------------------
// import csv
// ---------------------------------------------------------------------------

#[test]
fn limit_takes_the_most_recent_and_total_reports_the_whole_file() {
    let v = json_of(
        chse()
            .args(["--json", "import", "csv"])
            .arg(fixture("card-modern.csv"))
            .args(["--limit", "3"]),
    );
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(v["total"], 10, "total is the file, not the page");
    assert_eq!(items[0]["date"], "2026-07-18");
    assert_eq!(items[1]["date"], "2026-07-15");
    assert_eq!(items[2]["date"], "2026-07-14");
}

#[test]
fn since_and_until_bound_the_range_inclusively() {
    let v = json_of(
        chse()
            .args(["--json", "import", "csv"])
            .arg(fixture("card-modern.csv"))
            .args(["--since", "2026-07-10", "--until", "2026-07-15"]),
    );
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    for item in items {
        let d = item["date"].as_str().unwrap();
        assert!(
            ("2026-07-10"..="2026-07-15").contains(&d),
            "{d} out of range"
        );
    }
}

#[test]
fn text_mode_writes_a_table_to_stdout_and_notes_to_stderr() {
    chse()
        .args(["import", "csv"])
        .arg(fixture("card-modern.csv"))
        .assert()
        .success()
        // Curated columns, uppercased headers.
        .stdout(predicate::str::contains(
            "DATE | DESCRIPTION | AMOUNT | KIND | CATEGORY",
        ))
        .stdout(predicate::str::contains("ACME FAMILY CLINIC"))
        .stdout(predicate::str::contains("$142.10"))
        // Diagnostics never contaminate stdout.
        .stderr(predicate::str::contains("card-modern"));
}

#[test]
fn quiet_suppresses_the_stderr_note_but_not_the_data() {
    chse()
        .args(["-q", "import", "csv"])
        .arg(fixture("card-modern.csv"))
        .assert()
        .success()
        .stdout(predicate::str::contains("ACME FAMILY CLINIC"))
        .stderr(predicate::str::is_empty());
}

// ---------------------------------------------------------------------------
// import scan
// ---------------------------------------------------------------------------

#[test]
fn scan_finds_chase_exports_by_header_and_ignores_the_rest() {
    let v = json_of(
        chse()
            .args(["--json", "-q", "import", "scan"])
            .arg(fixtures_dir()),
    );
    assert_eq!(v["schema"], "chase-csv-file-list/v1");
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 6, "6 Chase-shaped fixtures at the top level");

    let paths: Vec<&str> = items.iter().map(|i| i["path"].as_str().unwrap()).collect();
    assert!(
        !paths.iter().any(|p| p.contains("not-chase")),
        "a foreign CSV must not be claimed: {paths:?}"
    );
    assert!(
        !paths.iter().any(|p| p.contains('/')),
        "paths are relative to the scanned root: {paths:?}"
    );

    // Every variant is represented and summarized.
    let variants: Vec<&str> = items
        .iter()
        .map(|i| i["variant"].as_str().unwrap())
        .collect();
    for expected in ["card-modern", "card-legacy", "checking"] {
        assert!(variants.contains(&expected), "missing variant {expected}");
    }
    let modern = items
        .iter()
        .find(|i| i["path"] == "card-modern.csv")
        .unwrap();
    assert_eq!(modern["transactions"], 10);
    assert_eq!(modern["since"], "2026-07-01");
    assert_eq!(modern["until"], "2026-07-18");

    // The malformed fixture reports its skips rather than hiding them.
    let bad = items
        .iter()
        .find(|i| i["path"] == "malformed-rows.csv")
        .unwrap();
    assert_eq!(bad["skipped"], 3);
}

#[test]
fn scan_descends_only_with_recursive() {
    let flat = json_of(
        chse()
            .args(["--json", "-q", "import", "scan"])
            .arg(fixtures_dir()),
    );
    let deep = json_of(
        chse()
            .args(["--json", "-q", "import", "scan"])
            .arg(fixtures_dir())
            .arg("--recursive"),
    );
    assert_eq!(flat["items"].as_array().unwrap().len(), 6);
    assert_eq!(deep["items"].as_array().unwrap().len(), 7);

    let paths: Vec<&str> = deep["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["path"].as_str().unwrap())
        .collect();
    assert!(paths.iter().any(|p| p.contains("nested")));
}

#[test]
fn scan_transactions_merges_every_file_newest_first_with_provenance() {
    let v = json_of(
        chse()
            .args(["--json", "-q", "import", "scan"])
            .arg(fixtures_dir())
            .arg("--transactions"),
    );
    assert_eq!(v["schema"], "transaction-list/v1");
    let items = v["items"].as_array().unwrap();
    assert_eq!(
        items.len(),
        26,
        "10 + 3 + 4 + 4 + 4 + 1 across the fixtures"
    );

    // Merged output is sorted newest first regardless of file order.
    let dates: Vec<&str> = items.iter().map(|i| i["date"].as_str().unwrap()).collect();
    let mut sorted = dates.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(dates, sorted);

    // Provenance survives the merge — otherwise a row is untraceable.
    for item in items {
        assert!(item["source_file"].is_string(), "row lost its source_file");
    }
    assert!(items.iter().any(|i| i["source_file"] == "card-legacy.csv"));
}

#[test]
fn scan_reports_a_directory_with_no_chase_exports_as_empty_not_an_error() {
    let empty = std::env::temp_dir().join("chse-surface-tests/empty-inbox");
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(empty.join("notes.txt"), "nothing here").unwrap();

    let v = json_of(chse().args(["--json", "-q", "import", "scan"]).arg(&empty));
    assert_eq!(v["schema"], "chase-csv-file-list/v1");
    assert!(v["items"].as_array().unwrap().is_empty());
}

#[test]
fn scan_uses_the_profiles_inbox_when_no_directory_is_given() {
    let home = Home::new();
    home.ok(&["profiles", "add", "home"]);
    home.chse()
        .args(["config", "set", "inbox"])
        .arg(fixtures_dir())
        .args(["--profile", "home"])
        .assert()
        .success();
    let v = home.ok(&["-q", "import", "scan", "--profile", "home"]);
    assert_eq!(v["items"].as_array().unwrap().len(), 6);
}

#[test]
fn a_missing_scan_directory_exits_4() {
    chse()
        .args(["--json", "import", "scan", "/nonexistent/inbox"])
        .assert()
        .code(4);
}

// ---------------------------------------------------------------------------
// Profiles: each account's inbox
// ---------------------------------------------------------------------------

/// A folder of exports of the test's own: two copies of fixtures.
fn exports(home: &Home, name: &str, files: &[&str]) -> PathBuf {
    let dir = home.dir.path().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(fixture(f), dir.join(f)).unwrap();
    }
    dir
}

fn scanned(v: &Value) -> Vec<String> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["path"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_command_that_reads_an_inbox_needs_a_profile_and_lists_them() {
    let home = Home::new();
    for args in [
        &["import", "scan"][..],
        &["config", "set", "inbox", "/exports"],
        &["config", "unset", "inbox"],
        &["mcp"],
        &["mcp", "--http", "--port", "8738"],
    ] {
        let v = home.fails(args, 2);
        assert_eq!(v["error"]["reason"], "profile_required", "{args:?}");
    }
    home.ok(&["profiles", "add", "home"]);
    home.ok(&["profiles", "add", "work"]);
    for args in [&["mcp"][..], &["mcp", "--http", "--port", "8738"]] {
        let v = home.fails(args, 2);
        let message = v["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("home") && message.contains("work"),
            "{args:?}: {message}"
        );
    }
    // Listing the tools needs no profile.
    home.chse().args(["mcp", "--list-tools"]).assert().success();
    let v = home.fails(&["import", "scan"], 2);
    let message = v["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("home, work") || message.contains("home") && message.contains("work"),
        "{message}"
    );
    let v = home.fails(&["import", "scan", "--profile", "other"], 2);
    assert_eq!(v["error"]["reason"], "profile_unknown");
}

#[test]
fn a_lone_profile_is_not_picked() {
    let home = Home::new();
    home.ok(&["profiles", "add", "home"]);
    home.chse()
        .args(["config", "set", "inbox"])
        .arg(fixtures_dir())
        .args(["--profile", "home"])
        .assert()
        .success();
    let v = home.fails(&["import", "scan"], 2);
    assert_eq!(v["error"]["reason"], "profile_required");
}

/// A command that acts on no profile refuses `--profile`, which would read
/// as if it chose something.
#[test]
fn a_command_that_acts_on_no_profile_refuses_one() {
    let home = Home::new();
    home.ok(&["profiles", "add", "home"]);
    for args in [
        &["info"][..],
        &["completions", "bash"],
        &["auth", "status"],
        &["profiles", "list"],
        &["config", "path"],
        &["config", "show"],
    ] {
        let mut full = args.to_vec();
        full.extend(["--profile", "home"]);
        let v = home.fails(&full, 2);
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("takes no --profile"),
            "{args:?}"
        );
    }
}

#[test]
fn adopt_names_0_2s_inbox_where_it_is_and_only_the_adopter_reads_it() {
    let home = Home::new();
    let before = exports(&home, "before", &["card-modern.csv", "checking.csv"]);
    home.before_profiles(&before);
    // Before adopting, nothing reads it.
    let v = home.fails(&["import", "scan"], 2);
    assert!(v["error"]["remedy"]
        .as_str()
        .unwrap()
        .contains("profiles adopt"));

    let v = home.ok(&["profiles", "adopt", "home"]);
    assert_eq!(v["action"], "adopted");
    let v = home.ok(&["-q", "import", "scan", "--profile", "home"]);
    assert_eq!(scanned(&v), ["card-modern.csv", "checking.csv"]);
    // Where 0.2 reads it, and cli-common's copy is 0.2's file.
    let config = home.config();
    assert_eq!(config["inbox"], before.to_str().unwrap());
    let copy = std::fs::read_to_string(home.config_dir().join("config.json.before-storage-names"))
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&copy).unwrap(),
        serde_json::json!({ "inbox": before })
    );

    // A profile added beside it reads nothing of it.
    home.ok(&["profiles", "add", "work"]);
    home.fails(&["import", "scan", "--profile", "work"], 2);
    // A second adopter is refused.
    home.fails(&["profiles", "adopt", "other"], 2);

    // The adopter's `config set` writes the top-level inbox, where 0.2 reads it.
    let moved = exports(&home, "moved", &["card-legacy.csv"]);
    home.chse()
        .args(["config", "set", "inbox"])
        .arg(&moved)
        .args(["--profile", "home"])
        .assert()
        .success();
    assert_eq!(home.config()["inbox"], moved.to_str().unwrap());
}

#[test]
fn with_no_inbox_from_before_there_is_nothing_to_adopt() {
    let home = Home::new();
    home.fails(&["profiles", "adopt", "home"], 2);
    assert_eq!(
        home.ok(&["profiles", "list"])["profiles"],
        serde_json::json!([])
    );
}

#[test]
fn each_profile_reads_its_own_inbox_and_a_rename_keeps_it() {
    let home = Home::new();
    let a = exports(&home, "a", &["card-modern.csv"]);
    let b = exports(&home, "b", &["checking.csv"]);
    home.ok(&["profiles", "add", "home"]);
    home.ok(&["profiles", "add", "work"]);
    for (profile, dir) in [("home", &a), ("work", &b)] {
        home.chse()
            .args(["config", "set", "inbox"])
            .arg(dir)
            .args(["--profile", profile])
            .assert()
            .success();
    }
    let read = |p: &str| scanned(&home.ok(&["-q", "import", "scan", "--profile", p]));
    assert_eq!(read("home"), ["card-modern.csv"]);
    assert_eq!(read("work"), ["checking.csv"]);
    assert!(home.config().get("inbox").is_none());

    home.ok(&["profiles", "rename", "work", "job"]);
    assert_eq!(read("job"), ["checking.csv"]);
    home.ok(&["profiles", "add", "work"]);
    home.fails(&["import", "scan", "--profile", "work"], 2);
}

/// The coordinator's rule: a removal forgets the setting and never touches the
/// person's folder or the files in it, for the adopter as for another.
#[test]
fn a_removal_forgets_the_inbox_and_leaves_the_folder_and_its_files() {
    let home = Home::new();
    let before = exports(&home, "before", &["card-modern.csv", "checking.csv"]);
    let own = exports(&home, "own", &["card-legacy.csv"]);
    home.before_profiles(&before);
    home.ok(&["profiles", "adopt", "home"]);
    home.ok(&["profiles", "add", "work"]);
    home.chse()
        .args(["config", "set", "inbox"])
        .arg(&own)
        .args(["--profile", "work"])
        .assert()
        .success();

    home.ok(&["profiles", "remove", "work", "--force"]);
    home.ok(&["profiles", "remove", "home", "--force"]);

    let config = home.config();
    assert!(config.get("inbox").is_none(), "{config}");
    assert_eq!(
        home.ok(&["profiles", "list"])["profiles"],
        serde_json::json!([])
    );
    // The adopter's removal takes cli-common's copy, which named its inbox.
    assert!(!home
        .config_dir()
        .join("config.json.before-storage-names")
        .exists());
    for (dir, files) in [
        (&before, &["card-modern.csv", "checking.csv"][..]),
        (&own, &["card-legacy.csv"]),
    ] {
        for f in files {
            assert_eq!(
                std::fs::read(dir.join(f)).unwrap(),
                std::fs::read(fixture(f)).unwrap(),
                "{f} is still there, unchanged"
            );
        }
    }
    // Nothing is left to adopt.
    home.fails(&["profiles", "adopt", "home"], 2);
}

/// chse 0.2's `mcp` read the folder from `CHSE_INBOX`. It chose what was read,
/// so it is refused by name, never ignored.
#[test]
fn the_old_inbox_variable_is_refused_not_ignored() {
    let home = Home::new();
    home.ok(&["profiles", "add", "home"]);
    for args in [&["mcp", "--profile", "home"][..], &["mcp"]] {
        let out = home
            .chse()
            .env("CHSE_INBOX", fixtures_dir())
            .args(args)
            .write_stdin("")
            .assert()
            .code(2);
        let err = String::from_utf8_lossy(&out.get_output().stderr).to_string();
        assert!(err.contains("CHSE_INBOX is no longer read"), "{err}");
        assert!(err.contains("--profile"), "{err}");
    }
}

/// Help says where each profile's inbox is kept and that a removal leaves the
/// folder.
#[test]
fn the_help_says_where_each_profiles_inbox_is() {
    for args in [
        &["--help"][..],
        &["profiles", "--help"],
        &["config", "--help"],
        &["import", "scan", "--help"],
        &["mcp", "--help"],
    ] {
        let out = chse().args(args).assert().success();
        let text = String::from_utf8_lossy(&out.get_output().stdout).to_string();
        assert!(text.contains("profiles.<NAME>.inbox"), "{args:?}: {text}");
        assert!(text.contains("top-level `inbox`"), "{args:?}");
        assert!(text.contains("leaves the folder"), "{args:?}");
    }
}

#[test]
fn every_profiles_subcommand_help_renders() {
    for sub in ["list", "add", "rename", "remove", "adopt", "leftovers"] {
        chse().args(["profiles", sub, "--help"]).assert().success();
    }
}

// ---------------------------------------------------------------------------
// The README's rollback and way back
// ---------------------------------------------------------------------------

/// The README's block that starts with `# <first>`, as the owner runs it.
fn readme_block(first: &str) -> String {
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
    let start = readme
        .find(&format!("```sh\n# {first}\n"))
        .unwrap_or_else(|| panic!("README has no block `# {first}`"));
    let body = &readme[start + "```sh\n".len()..];
    body[..body.find("```").unwrap()].to_string()
}

/// Runs `block` with nothing but `PATH` and the test's `HOME`, so a command
/// added to it can never reach the installed binary or the real config.
/// Whether it succeeded.
fn run_block(home: &Path, xdg: Option<&Path>, block: &str) -> bool {
    let mut sh = std::process::Command::new("sh");
    sh.args(["-c", block])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home);
    if let Some(xdg) = xdg {
        sh.env("XDG_CONFIG_HOME", xdg);
    }
    let out = sh.output().unwrap();
    if !out.status.success() {
        eprintln!("block stopped: {}", String::from_utf8_lossy(&out.stderr));
    }
    out.status.success()
}

/// What 0.2.1 did to the config while it was installed.
#[derive(Clone, Copy, Debug)]
enum Under02 {
    Nothing,
    Rewrote,
    Deleted,
}

const SAVED: [&str; 3] = [
    "config.json",
    "config.json.profiles",
    "config.json.from-0.2",
];

impl Home {
    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.config_dir().join(name)).ok()
    }

    /// Runs the README's block twice; both runs must succeed, and the second
    /// must change nothing.
    fn twice(&self, block: &str) {
        let xdg = self.xdg.as_deref();
        assert!(run_block(self.dir.path(), xdg, block));
        let one: Vec<_> = SAVED.iter().map(|f| self.file(f)).collect();
        assert!(run_block(self.dir.path(), xdg, block), "the second run");
        let two: Vec<_> = SAVED.iter().map(|f| self.file(f)).collect();
        assert_eq!(one, two, "the second run changed nothing");
    }
}

/// The README's "roll back" and "way back", each run twice, from each starting
/// state: no config, a 0.2 config, and a 0.3 config with a profile added beside
/// the adopted one; for the last, with 0.2.1 leaving the config alone,
/// rewriting it, and the config deleted meanwhile.
#[test]
fn the_documented_rollback_and_way_back_are_safe_to_run_twice() {
    rollback_and_way_back(Home::new);
}

/// The same with XDG_CONFIG_HOME set to a folder other than `~/.config`: the
/// blocks find the config where chse does, and leave `~/.config` alone.
#[test]
fn the_documented_rollback_and_way_back_follow_xdg_config_home() {
    rollback_and_way_back(Home::with_xdg);
    let h = Home::with_xdg();
    let before = exports(&h, "before", &["card-modern.csv"]);
    h.before_profiles(&before);
    h.ok(&["profiles", "adopt", "home"]);
    h.twice(&readme_block("roll back"));
    assert!(h.file("config.json.profiles").is_some());
    // Only the config's lock is under ~/.config (cli-common keeps it under
    // HOME); no config and no copy is.
    let default = h.dir.path().join(".config").join("chse");
    for f in SAVED.iter().chain(&["config.json.before-storage-names"]) {
        assert!(!default.join(f).exists(), "{f} under ~/.config");
    }
}

fn rollback_and_way_back(new: fn() -> Home) {
    let back = readme_block("roll back");
    let forward = readme_block("way back");

    // No config at all: both blocks do nothing.
    let h = new();
    h.twice(&back);
    h.twice(&forward);
    assert!(!h.config_dir().exists());

    // A 0.2 config, no profiles: nothing to save, nothing to put back.
    let h = new();
    let before = exports(&h, "before", &["card-modern.csv"]);
    h.before_profiles(&before);
    let old = h.file("config.json").unwrap();
    h.twice(&back);
    assert_eq!(h.file("config.json.profiles"), None);
    h.twice(&forward);
    assert_eq!(h.file("config.json"), Some(old));
    assert_eq!(h.file("config.json.from-0.2"), None);

    // A 0.3 config, with the adopted profile and one added.
    for under in [Under02::Nothing, Under02::Rewrote, Under02::Deleted] {
        let h = new();
        let before = exports(&h, "before", &["card-modern.csv"]);
        let own = exports(&h, "own", &["checking.csv"]);
        h.before_profiles(&before);
        let old = h.file("config.json").unwrap();
        h.ok(&["profiles", "adopt", "home"]);
        h.ok(&["profiles", "add", "work"]);
        h.chse()
            .args(["config", "set", "inbox"])
            .arg(&own)
            .args(["--profile", "work"])
            .assert()
            .success();
        let upgraded = h.file("config.json").unwrap();
        // cli-common's copy is 0.2's file, with no profiles.
        assert_eq!(h.file("config.json.before-storage-names"), Some(old));

        h.twice(&back);
        assert_eq!(
            h.file("config.json.profiles").as_deref(),
            Some(upgraded.as_str())
        );
        // 0.2.1 reads the top-level inbox of the file as it is.
        let v: Value = serde_json::from_str(&upgraded).unwrap();
        assert_eq!(v["inbox"], before.to_str().unwrap());

        match under {
            Under02::Nothing => {}
            // 0.2.1's `config set inbox` writes the file without `profiles`.
            Under02::Rewrote => std::fs::write(
                h.config_dir().join("config.json"),
                serde_json::json!({ "inbox": "/exports/elsewhere" }).to_string(),
            )
            .unwrap(),
            Under02::Deleted => std::fs::remove_file(h.config_dir().join("config.json")).unwrap(),
        }
        // A second rollback after 0.2.1 wrote keeps the saved profiles.
        h.twice(&back);
        assert_eq!(
            h.file("config.json.profiles").as_deref(),
            Some(upgraded.as_str()),
            "{under:?}"
        );

        h.twice(&forward);
        assert_eq!(
            h.file("config.json").as_deref(),
            Some(upgraded.as_str()),
            "{under:?}"
        );
        assert_eq!(
            h.file("config.json.profiles"),
            None,
            "{under:?}: no stale copy is left"
        );
        let from_02 = h.file("config.json.from-0.2");
        match under {
            Under02::Rewrote => assert!(from_02.unwrap().contains("/exports/elsewhere")),
            _ => assert_eq!(from_02, None, "{under:?}"),
        }
        // Both profiles read their own inbox again.
        for (profile, file) in [("home", "card-modern.csv"), ("work", "checking.csv")] {
            let v = h.ok(&["-q", "import", "scan", "--profile", profile]);
            assert_eq!(scanned(&v), [file], "{under:?} {profile}");
        }
    }
}

/// Every file under `dir`, with its contents, sorted by path.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries {
            let path = e.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// `import csv`, `import inspect` and `import scan <DIR>` read what the caller
/// names and nothing kept (lnc's rule): they work without `--profile`, and then
/// neither read nor write the config, so even a broken one is no error. A
/// `--profile` given is checked, a read of the config only: a known one works,
/// an unknown one is exit 2. Nothing is written either way.
#[test]
fn a_read_of_what_the_caller_names_works_without_a_profile_and_checks_one_given() {
    let card = fixture("card-modern.csv");
    let card = card.to_str().unwrap();
    let dir = fixtures_dir();
    let dir = dir.to_str().unwrap();
    let reads: [&[&str]; 3] = [
        &["-q", "import", "csv", card],
        &["-q", "import", "inspect", card],
        &["-q", "import", "scan", dir],
    ];

    // Empty home: nothing is made.
    let home = Home::new();
    for args in reads {
        home.ok(args);
    }
    assert!(
        tree(home.dir.path()).is_empty(),
        "{:?}",
        tree(home.dir.path())
    );

    // A config that does not parse is not read without --profile.
    std::fs::create_dir_all(home.config_dir()).unwrap();
    std::fs::write(home.config_dir().join("config.json"), "{not json").unwrap();
    for args in reads {
        home.ok(args);
    }

    // With profiles and an inbox: nothing changes, with or without --profile.
    let home = Home::new();
    let before = exports(&home, "before", &["checking.csv"]);
    home.before_profiles(&before);
    home.ok(&["profiles", "adopt", "home"]);
    home.ok(&["profiles", "add", "work"]);
    let was = tree(home.dir.path());
    for args in reads {
        let v = home.ok(args);
        assert_eq!(
            v,
            home.ok(&[args, &["--profile", "home"][..]].concat()),
            "{args:?}"
        );
        home.ok(&[args, &["--profile", "work"][..]].concat());
        let e = home.fails(&[args, &["--profile", "nobody"][..]].concat(), 2);
        assert_eq!(e["error"]["reason"], "profile_unknown", "{args:?}");
        let e = home.fails(&[args, &["--profile", "Not A Name"][..]].concat(), 2);
        assert_eq!(e["error"]["code"], "usage", "{args:?}");
    }
    assert_eq!(tree(home.dir.path()), was, "nothing was written");
}
