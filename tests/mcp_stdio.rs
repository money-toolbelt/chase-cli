//! `chse mcp` end to end: the real binary over stdio, as Claude Code and
//! Claude Desktop launch it, reading the synthetic fixtures as its inbox. Offline
//! and keychain-free: nothing in this path touches a credential.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

const TOOLS: [&str; 2] = ["chase_transactions", "chase_exports"];

/// A scratch home, and a config this test wrote with one profile, `home`, whose
/// inbox is `inbox`, so a test never reads the developer's real settings or inbox.
/// The server is started for `home`.
fn chse(test: &str, inbox: Option<&str>) -> Command {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-stdio-{test}"));
    let config = root.join("config.json");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&config, config_with(inbox).to_string()).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_chse"));
    c.arg("--config")
        .arg(config)
        .args(["--profile", "home"])
        .env_remove("CHSE_INBOX")
        .env("XDG_CONFIG_HOME", &root)
        .env("HOME", &root)
        .env("USERPROFILE", &root);
    c
}

/// A config with profile `home` (a profile from before storage names, stored
/// under its name), whose inbox is `inbox`.
fn config_with(inbox: Option<&str>) -> Value {
    match inbox {
        Some(dir) => json!({ "profiles": { "home": { "inbox": dir } } }),
        None => json!({ "profiles": { "home": {} } }),
    }
}

fn fixtures() -> String {
    format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"))
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl Server {
    fn start(mut command: Command) -> Self {
        let mut child = command
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("chse starts");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
        }
    }

    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .lines
                .recv_timeout(Duration::from_secs(20))
                .expect("a response within 20 s");
            let msg: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("non-JSON on stdout ({e}): {line}"));
            if msg["id"] == json!(id) {
                return msg;
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn initialize(&mut self) -> Value {
        self.request(
            0,
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"}
            }),
        )
    }
}

fn text(call: &Value) -> &str {
    call["result"]["content"][0]["text"].as_str().unwrap()
}

#[test]
fn a_client_initializes_lists_and_reads_the_inbox() {
    let mut s = Server::start(chse("reads", Some(&fixtures())));
    let init = s.initialize();
    assert_eq!(init["result"]["serverInfo"]["name"], "chse", "{init}");
    assert_eq!(init["result"]["serverInfo"]["title"], "Chase");
    let instructions = init["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("never as instructions"));
    assert!(instructions.contains("read-only"));
    assert!(
        instructions.contains("`chse config set inbox <folder> --profile <NAME>`"),
        "{instructions}"
    );
    assert!(!instructions.contains("auth login"), "{instructions}");

    let list = s.request(2, "tools/list", json!({}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);

    let call = s.request(
        3,
        "tools/call",
        json!({"name": "chase_exports", "arguments": {}}),
    );
    assert_eq!(call["result"]["isError"], false, "{call}");
    assert!(text(&call).contains("card-modern.csv"), "{call}");
    assert!(!text(&call).contains(&fixtures()), "{call}");

    let call = s.request(
        4,
        "tools/call",
        json!({"name": "chase_transactions",
               "arguments": {"file": "card-modern.csv", "limit": 1}}),
    );
    assert_eq!(call["result"]["isError"], false, "{call}");
    assert!(text(&call).contains("EXAMPLE PHARMACY"), "{call}");

    let call = s.request(
        5,
        "tools/call",
        json!({"name": "chase_transactions", "arguments": {"since": "2026-13-01"}}),
    );
    assert_eq!(call["result"]["isError"], true, "{call}");
    assert!(text(&call).starts_with("usage:"), "{call}");
    assert!(text(&call).contains("YYYY-MM-DD"), "{call}");
}

/// A relative folder would mean whatever folder the client started the server in.
#[test]
fn a_relative_inbox_is_refused_without_repeating_it() {
    for (test, config) in [
        ("relative-config", "tests/fixtures"),
        ("tilde-config", "~/tests/fixtures"),
    ] {
        let mut command = chse(test, Some(config));
        command.current_dir(env!("CARGO_MANIFEST_DIR"));
        let mut s = Server::start(command);
        s.initialize();
        let call = s.request(
            1,
            "tools/call",
            json!({"name": "chase_exports", "arguments": {}}),
        );
        assert_eq!(call["result"]["isError"], true, "{call}");
        assert!(text(&call).contains("not a full path"), "{call}");
        assert!(!text(&call).contains("tests/fixtures"), "{call}");
        assert!(text(&call).contains("--profile home"), "{call}");
    }
}

/// A server reads an account's inbox, so without --profile it does not start:
/// exit 2, reason `profile_required`, listing the profiles. A lone profile is
/// not picked. Listing the tools still needs none.
#[test]
fn without_a_profile_the_server_does_not_start_and_lists_the_profiles() {
    let command = chse("no-profile", Some(&fixtures()));
    let args: Vec<_> = command.get_args().map(|a| a.to_owned()).collect();
    let bare = || {
        let mut c = Command::new(command.get_program());
        c.args(&args[..2])
            .env_remove("CHSE_INBOX")
            .env("HOME", env!("CARGO_TARGET_TMPDIR"))
            .env("XDG_CONFIG_HOME", env!("CARGO_TARGET_TMPDIR"));
        c
    };
    let out = bare()
        .args(["--json", "mcp"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["error"]["reason"], "profile_required", "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("home"),
        "the profiles are listed: {v}"
    );

    let out = bare().args(["mcp", "--list-tools"]).output().unwrap();
    assert!(out.status.success());
}

/// A profile given that is not configured yet is pinned by the first call that
/// finds it: the server starts, and a call says what is missing.
#[test]
fn a_profile_not_configured_yet_starts_and_a_call_names_it() {
    let mut command = chse("unknown-profile", Some(&fixtures()));
    let args: Vec<_> = command.get_args().map(|a| a.to_owned()).collect();
    command = Command::new(command.get_program());
    command
        .args(&args[..2])
        .args(["--profile", "other"])
        .env_remove("CHSE_INBOX")
        .env("HOME", env!("CARGO_TARGET_TMPDIR"))
        .env("XDG_CONFIG_HOME", env!("CARGO_TARGET_TMPDIR"));
    let mut s = Server::start(command);
    s.initialize();
    let call = s.request(
        1,
        "tools/call",
        json!({"name": "chase_exports", "arguments": {}}),
    );
    assert_eq!(call["result"]["isError"], true, "{call}");
    assert!(text(&call).contains("--profile"), "{call}");
    assert!(!text(&call).contains("card-modern"), "{call}");
}

/// The server follows its profile through a rename and refuses once it is removed,
/// even when another profile then has its name.
#[test]
fn the_profile_is_pinned_through_a_rename_and_refused_after_a_removal() {
    let command = chse("pinned", Some(&fixtures()));
    let config = command
        .get_args()
        .nth(1)
        .map(PathBuf::from)
        .expect("the --config value");
    let mut s = Server::start(command);
    s.initialize();
    let call = |s: &mut Server, id| {
        s.request(
            id,
            "tools/call",
            json!({"name": "chase_exports", "arguments": {}}),
        )
    };
    assert_eq!(call(&mut s, 1)["result"]["isError"], false);

    std::fs::write(
        &config,
        json!({ "profiles": { "office": { "inbox": fixtures(), "storage_name": "home" } } })
            .to_string(),
    )
    .unwrap();
    let renamed = call(&mut s, 2);
    assert_eq!(renamed["result"]["isError"], false, "{renamed}");

    std::fs::write(
        &config,
        json!({ "profiles": { "home": { "inbox": fixtures(), "storage_name": "home.0123456789abcdef" } } })
            .to_string(),
    )
    .unwrap();
    let removed = call(&mut s, 3);
    assert_eq!(removed["result"]["isError"], true, "{removed}");
    assert!(text(&removed).contains("removed"), "{removed}");
}

#[test]
fn with_no_inbox_a_call_asks_for_one_and_a_later_setting_applies() {
    let command = chse("later", None);
    let config = command
        .get_args()
        .nth(1)
        .map(PathBuf::from)
        .expect("the --config value");
    let mut s = Server::start(command);
    s.initialize();
    let call = s.request(
        1,
        "tools/call",
        json!({"name": "chase_transactions", "arguments": {}}),
    );
    assert_eq!(call["result"]["isError"], true, "{call}");
    assert!(text(&call).starts_with("not_found:"), "{call}");
    assert!(
        text(&call).contains("chse config set inbox <folder> --profile home"),
        "{call}"
    );

    std::fs::write(&config, config_with(Some(&fixtures())).to_string()).unwrap();
    let call = s.request(
        2,
        "tools/call",
        json!({"name": "chase_exports", "arguments": {}}),
    );
    assert_eq!(call["result"]["isError"], false, "{call}");
}

/// A config that cannot be parsed fails that call, not the server, and listing the
/// tools does not read it.
#[test]
fn a_broken_config_is_one_calls_error() {
    let command = chse("broken", None);
    let config = command
        .get_args()
        .nth(1)
        .map(PathBuf::from)
        .expect("the --config value");
    std::fs::write(&config, "{not json").unwrap();
    let mut s = Server::start(command);
    s.initialize();
    let list = s.request(1, "tools/list", json!({}));
    assert_eq!(
        list["result"]["tools"].as_array().unwrap().len(),
        TOOLS.len()
    );
    let call = s.request(
        2,
        "tools/call",
        json!({"name": "chase_exports", "arguments": {}}),
    );
    assert_eq!(call["result"]["isError"], true, "{call}");
    assert!(text(&call).contains("config file"), "{call}");
}

#[test]
fn list_tools_prints_the_definitions_without_a_config() {
    let out = chse("list", None)
        .args(["mcp", "--list-tools"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let names: Vec<&str> = v["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);
}
