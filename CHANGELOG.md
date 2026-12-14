# Changelog

All notable changes to `chase-cli` are documented here. Newest first. The project
follows [SemVer](https://semver.org/); until 1.0, minors carry the breaking-change
signal.

## 0.3.0 (unreleased)

**Breaking**

- **Each account is a profile with its own inbox, and every command that reads an inbox
  needs `--profile <NAME>`**: `import scan` without a DIR, `config set|unset`, and `mcp`.
  There is no default, also with one profile, and no variable names one. Without it a
  command exits 2 (reason `profile_required`) and lists the profiles; `chse mcp` without
  it does not start at all, over stdio or `--http`. `mcp --list-tools` and
  `mcp --new-token` act on no account and need none.
  Callers must pass it: the Claude Code plugin's `chse mcp`, an `mcp add` made by hand,
  a launchd agent for `mcp --http`.
- `import csv`, `import inspect` and `import scan <DIR>` read what they are given and
  nothing kept, so they work without `--profile`, as in 0.2. A `--profile` given is
  checked against the configured profiles (exit 2 for an unknown name), and nothing is
  written. `info`, `completions`, `self-update`, `auth status`, `config path|show` and
  `profiles …` act on no profile, need no `--profile` and refuse one (exit 2).
- **Run `chse profiles adopt <NAME>` once** to keep 0.2's `inbox`: it becomes that
  profile's, where it is, at the top of `config.json`, where 0.2 reads it. No other profile
  reads it, and nothing reads it without `--profile`. README, "Upgrading from 0.2".
- `CHSE_INBOX` is no longer read. `chse mcp` refuses to start while it is set (exit 2,
  naming `--profile`), so a client that set it never reads another folder.
- The Claude Desktop extension asks for a chse profile instead of a folder, and passes it
  as `--profile`; the profile's folder is set in a terminal with
  `chse config set inbox <folder> --profile <NAME>`.
- `config show` prints the file as it is: the profiles, each with its `inbox`, and the
  top-level `inbox`, which is now only the adopted profile's. It has no schema, and no
  caller on this machine reads it.

**New**

- `chse profiles list|add|rename|remove|adopt|leftovers` (cli-common's `profile-list/v1`,
  `profile-change/v1`). A rename keeps the inbox. **`profiles remove` forgets the
  profile's `inbox` setting and never touches the folder or the files in it.** chse keeps
  nothing else per profile, so `profiles leftovers` lists nothing.
- `chse mcp` needs `--profile <NAME>` to start: without it, exit 2 (reason
  `profile_required`) listing the profiles, and nothing is served. `mcp --list-tools` and
  `mcp --new-token` need none. The server follows its profile through a rename and refuses
  every call once it is removed.
- `--help` says where each profile's inbox is kept.
- Every config write takes the config's lock (`ConfigStore::update`); a lock held by
  another process for over 10 s is exit 5.
- cli-common v0.57.0, up from v0.27.0. serde_json is updated for three advisories, and
  serde and pin-project-lite are off yanked versions.

### Rolling back to 0.2.1

0.2.1 reads `config.json` as it is: the top-level `inbox` the adopted profile keeps; it
ignores the profiles. Its `config set|unset` drop them, so the README's "roll back" block
first copies a config that holds profiles to `config.json.profiles` (safe to run twice; it
never copies a file without profiles). cli-common's `config.json.before-storage-names` is
the config as 0.2 left it, older than `config.json`. Profiles added under 0.3 are not read
by 0.2.1, and an MCP server started with `--profile` does not start under it. No folder of
exports is touched either way.

### Way back

Install 0.3 and run the README's "way back" block. It puts the saved profiles back when
0.2.1 rewrote the config or it was deleted, keeping a rewritten file as
`config.json.from-0.2`, and deletes the saved copy when 0.2.1 left the config alone. Set
again an inbox 0.2.1 changed: `chse config set inbox <folder> --profile <NAME>`.

## 0.2.1 — 2026-11-03

- `chase_transactions` and `chase_exports` page by position, so a row that arrives between pages,
  from a new export, repeats nothing and skips nothing. Rows of the same day now run in a fixed order
  of their own. A cursor from an earlier version still works, as the count of rows it holds.
- cli-common v0.27.0, up from v0.21.0.

## 0.2.0 — 2026-11-03

- `chse mcp`: read-only tools for Claude, `chase_transactions` and `chase_exports`, over
  the CSV exports in your configured `inbox`. They run over stdio for Claude Code and
  Claude Desktop, and with `--http` on 127.0.0.1 behind a bearer token for Claude on the
  web and mobile through your own Cloudflare Worker and tunnel. No tool takes a path, so
  a model can read nothing outside that folder.
- `mcp --new-token` can write one keychain item, the `--http` bearer token. That is the
  first credential this CLI can hold; it signs in to nothing at Chase.
- Releases are cut by pushing a tag, no longer by merging a version bump. They attach
  `chse-<version>.mcpb`, a Claude Desktop extension, and a Windows x86_64 tarball, and a
  release is published only once every asset is there.
- `self-update` says to restart a running `chse mcp --http` and to install the new
  `.mcpb`.
- cli-common v0.21.0, up from v0.15.1. The minimum Rust version is 1.89.
