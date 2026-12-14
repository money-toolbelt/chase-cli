# chase-cli (`chse`)

Turn Chase's own CSV activity exports into clean, schema-tagged transaction
data — for feeding a tax-deduction scan (medical, rental-property services)
without hand-editing spreadsheets.

Unofficial; not affiliated with or endorsed by JPMorgan Chase & Co.

Conforms to the `piekstra-cli/1` spec ([cli-common](https://github.com/piekstra/cli-common)).

> **Offline-first, and there is no portal login.** JPMorgan Chase publishes no
> personal-banking API a customer can self-serve against, and finished
> eliminating third-party screen scraping in 2022. So this CLI does the thing
> that actually works, completely: it parses the export Chase hands you.
> The full reasoning, research, and the realistic future paths are in
> [`docs/api.md`](docs/api.md).

## Install

```sh
make install     # cargo install --path . --force, then re-sign on macOS
```

## Getting the data out of Chase

Sign in → pick the account → **Activity** → the download icon → **CSV**. Card
accounts also offer statement PDFs and `.QFX`/`.OFX`/`.QBO`; this tool reads
the CSV.

## Quickstart

```sh
# Parse one export.
chse import csv ~/Downloads/Chase_Activity.csv

# Just the 2025 tax year, as JSON.
chse import csv activity.csv --since 2025-01-01 --until 2025-12-31 --json

# One profile per account, each with its own inbox folder.
chse profiles add home
chse config set inbox ~/Drive/inbox --profile home

# What Chase exports are sitting in that account's inbox?
chse import scan --profile home
chse import scan --profile home --recursive --transactions --json   # merged, newest first

# Why didn't that file parse?
chse import inspect weird.csv
```

## Profiles

A folder of one account's Chase exports is that account's data, so each account is a
profile with its own `inbox`. Every command that reads an inbox needs
`--profile <NAME>`: `import scan` without a folder, `config set|unset` and `mcp`. There
is no default profile, no variable picks one, and a lone profile is never picked: without
`--profile` such a command exits 2 (reason `profile_required`) and lists the profiles.
`chse mcp` checks this at the start and does not serve; `mcp --list-tools` and
`mcp --new-token` read no inbox and need no `--profile`.
Commands that read a file or folder you name (`import csv`, `import inspect`,
`import scan <DIR>`) read no inbox and nothing kept, so they work without `--profile`.
Given one, they check it against the configured profiles (exit 2 for an unknown name)
and write nothing. `info`, `completions`, `self-update`, `auth status`, `config path|show`
and `profiles …` act on no profile and need no `--profile`; they refuse one (exit 2).

Where each profile's inbox is kept: a setting in chse's config file (`chse config path`),
`profiles.<NAME>.inbox`, or, for the profile that adopted the inbox chse 0.2 used, the
top-level `inbox`, where 0.2 reads it. chse keeps no copy of the exports, and nothing
under the profile's storage name.

`chse profiles list|add|rename|remove|adopt|leftovers` are cli-common's
(`profile-list/v1`, `profile-change/v1`). A rename keeps the inbox. **`profiles remove`
forgets the profile's `inbox` setting and nothing else: the folder and every file in it
are yours, and chse never deletes, moves or changes them.** `profiles leftovers` always
lists nothing, since chse keeps nothing outside the config.

## Upgrading from 0.2

chse 0.2 had one `inbox`, at the top of `config.json`. It becomes one profile's with:

```sh
chse profiles adopt home
```

The setting stays where it is, at the top of `config.json`, where 0.2 reads it, and
`chse config set inbox <folder> --profile home` writes it there. No other profile reads
it, and nothing reads it without `--profile home`. Then pass `--profile home` to
`import scan`, `config set|unset` and `mcp`, and update every caller (the Claude Code
plugin, an `mcp add` you made yourself, the Claude Desktop extension's settings).
`CHSE_INBOX` is no longer read: `chse mcp` refuses to start while it is set (exit 2).

The profiles are in `config.json`, under `profiles`, as in every family CLI. The first
`profiles` command that writes them keeps the file as it was at
`config.json.before-storage-names` beside it (cli-common's copy): the config as 0.2
left it, with its `inbox` and no profiles. Removing the adopted profile, or
`config unset inbox --profile <NAME>` of it, deletes that copy, since it names its
folder.

`config show` prints the file as it is. Its top-level `inbox` is now only the adopted
profile's; each profile's own is under `profiles`.

### Where the config is

The steps below act on the config file chse uses by default,
`${XDG_CONFIG_HOME:-$HOME/.config}/chse/config.json` (`chse config path` prints it), and the
blocks find it the same way. If you run chse with `--config <PATH>`, apply the same steps to
that file: in each block, put the path of its folder in `d` and its name in place of
`config.json`. The copies are then `<PATH>.before-storage-names`, `<PATH>.profiles` and
`<PATH>.from-0.2`.

### Rolling back to 0.2.1

0.2.1 needs no file put back: it reads `config.json` as it is, ignoring `profiles`, and
finds the top-level `inbox` the adopted profile keeps. `config.json.before-storage-names`
is the config exactly as 0.2 left it, but it is older than `config.json`: an `inbox` set
since is not in it, and it has no profiles.

What 0.2.1 does not keep is the profiles: its `config set` and `config unset` write
`config.json` without them. So save them before installing 0.2.1:

```sh
# roll back
d="${XDG_CONFIG_HOME:-$HOME/.config}/chse"; if grep -qs '"profiles"' "$d/config.json"; then cp -p "$d/config.json" "$d/config.json.profiles"; fi
```

It copies only a file that holds profiles, so it is safe to run twice, and after 0.2.1
rewrote the config it keeps the saved one. With no config, or one without profiles, it
does nothing. The profiles added under 0.3 are not read by 0.2.1; their folders are
untouched. An MCP server started with `--profile` (the plugin, an `mcp add`, a launchd
agent) does not start under 0.2.1: put back `chse mcp` without it, and restart.

### Way back to 0.3

Install 0.3, then:

```sh
# way back
d="${XDG_CONFIG_HOME:-$HOME/.config}/chse"
if [ -e "$d/config.json.profiles" ]; then
  if grep -qs '"profiles"' "$d/config.json"; then rm "$d/config.json.profiles"
  else
    if [ -e "$d/config.json" ]; then cp -p "$d/config.json" "$d/config.json.from-0.2"; fi
    mv "$d/config.json.profiles" "$d/config.json"
  fi
fi
```

- 0.2.1 did not write the config: it still holds the profiles, and the saved copy, now
  the older one, is deleted.
- 0.2.1 rewrote it (`config set|unset inbox`): the saved profiles come back, and 0.2.1's
  file is kept as `config.json.from-0.2`. The inbox 0.2.1 set is not in the restored
  file: set it again with `chse config set inbox <folder> --profile <NAME>`.
- The config was deleted while 0.2.1 was installed: the saved profiles come back.
- Nothing was saved: the block does nothing. If `chse profiles list` is empty and
  `config.json` has a top-level `inbox`, `chse profiles adopt <NAME>` takes it again.

The block is safe to run twice. Put `--profile <NAME>` back on the MCP server's command.

### Leaving 0.3 for good

Remove each profile you added under 0.3 (`chse profiles remove <NAME>`), not the adopted
one, whose removal forgets the top-level `inbox` 0.2.1 reads. None of this touches a
folder of exports. Then install 0.2.1 and delete `config.json.profiles` and
`config.json.before-storage-names` beside `config.json`.

## Commands

| Command | Emits |
|---|---|
| `import csv <FILE>` | `transaction-list/v1` |
| `import scan [DIR]` | `chase-csv-file-list/v1` — Chase-shaped CSVs found by header signature in DIR (works without `--profile`), or in the inbox of `--profile <NAME>` |
| `import scan --transactions` | `transaction-list/v1`, merged across every file found |
| `import inspect <FILE>` | `chase-csv-file/v1` — variant, counts, date span, per-row errors |
| `auth status` | `auth-status/v1` — always `required: false` |
| `config path\|show\|set\|unset` | settings: each profile's `inbox` (`set`/`unset` need `--profile`) |
| `profiles list\|add\|rename\|remove\|adopt\|leftovers` | `profile-list/v1`, `profile-change/v1` ([above](#profiles)) |
| `mcp --profile <NAME> [--list-tools\|--http --port N\|--new-token]` | read-only tools for Claude ([below](#use-with-claude)) |
| `self-update [--check]` | `self-update/v1` |
| `completions <shell>`, `info` | — |

Global flags: `--json`, `-v/--verbose`, `-q/--quiet`, `--no-color`,
`--config <PATH>`, `--profile <NAME>`. List commands take `--limit N`, `--since`, `--until` (ISO
`YYYY-MM-DD`); `--limit` returns the *most recent* N. `--strict` turns skipped
rows into a hard failure.

Exit codes: `0` ok · `2` usage, also a missing or unknown `--profile`, `--profile` on a command that acts on no profile, or `CHSE_INBOX` set for `mcp` · `3` `mcp --http` without a bearer token · `4`
file/directory not found · `5` not a recognized Chase export, `--strict` with
unparseable rows, or the config lock held by another process for over 10 s (retry).

## Formats handled

Four export variants, detected by header signature — current card exports (with
and without `Memo`), the legacy `Type,Trans Date,…` card export, and
checking/savings. Plus the quirks: UTF-8 BOM, the checking export's trailing
comma, quoted commas, thousands separators, and spreadsheet round-trips (ISO /
`M/D/YY` / long-form dates, `($142.10)` accounting negatives, trailing minus).
See [`docs/api.md` §3](docs/api.md) for the table and the traps.

**The one thing to know:** Chase writes purchases **negative**. This tool emits
the family convention — **charges positive, payments and refunds negative** —
so a `-142.10` clinic charge comes out as `142.10` / `kind: "charge"`. Money is
always an exact string decimal, never a float. Running balances are not flipped.

## Use with Claude

`chse mcp` serves two read-only tools over MCP, so Claude can answer questions about
the Chase activity you downloaded. There is no hosted service and no connection to
Chase: the tools run on your computer, in your copy of `chse`, and read the CSV files in
one folder: the inbox of the profile the server was started with
(`chse mcp --profile <NAME>`).

| Tool | Answers |
| --- | --- |
| `chase_transactions` | What was spent over a period, on what, at which merchant? Rows newest first, with the count and net total of everything matching across pages, narrowed by `since`/`until`, `description`, `category`, `kind` or `file` |
| `chase_exports` | Which accounts and dates do my files cover? Each export's `file` (the name relative to the folder, the `path` of `import scan --json`), `variant`, row count and date span, and how many CSV files were not Chase's |

No tool can move money or change anything: there is no Chase account behind them, only
your files. No tool takes a path. They read the folder you set with `chse config set
inbox <folder> --profile <NAME>` for the server's profile, read again on each call, so a new download or a new setting applies at
once. It has to be a full path: a relative one would mean whatever folder Claude started
the server in, so the tools refuse it (the `import` commands still take one). `file` picks
from the names `chase_exports` gives, and `recursive` reaches that folder's subfolders.

An answer says what it could not cover. `data_through` is the last date in your files,
and nothing later is known. A row or a whole export that could not be read, or a file that
could not even be opened, makes `complete` false, with a count or the file's name, and
never the row's contents. A row identical to one in another export is counted in
`possible_duplicates`, because it may be one transaction downloaded twice, or two that look
alike on different accounts. Rows are not removed, so `total_amount` counts both; `file`
reads one export.

A run of 8 or more digits in a description, memo or file name comes back as its last four
(`****1234`), since a checking export's descriptions can carry an account number. A date
stamp in a file name stays, and two names that mask alike get a suffix (`~2`). Results
are concise by default (`response_format: "detailed"` adds the post date, memo, Chase's
type, the running balance, the check number and the file), 25 rows a page with a cursor
for more. Descriptions come from Chase and other parties; the server tells Claude to
treat them as data, not instructions.

**Set the folder first.** [Download CSV activity](#getting-the-data-out-of-chase) into a
folder and run `chse profiles add <NAME>` (or `chse profiles adopt <NAME>` for 0.2's
inbox) and `chse config set inbox <folder> --profile <NAME>`, with its full path. Until
then, the tools say so. The server needs `--profile <NAME>`: without it, it does not start
(exit 2, reason `profile_required`, listing the profiles). `chse mcp --list-tools` needs
none. A profile given is pinned: the server follows it through a rename and refuses every
call once it is removed. One not configured yet is found by the first call after
`profiles add`.

**Claude Code.** Add the `chase-cli` plugin from the
[piekstra plugin marketplace](https://github.com/piekstra/claude-plugins):

```console
$ claude plugin marketplace add piekstra/claude-plugins
$ claude plugin install chase-cli@piekstra-plugins
```

or register the server yourself:

```console
$ claude mcp add chase -- chse mcp --profile <NAME>
```

The plugin's command must name your profile too: until it passes `--profile`, the server
does not start.

**Claude Desktop.** Download `chse-<version>.mcpb` from the
[latest release](https://github.com/money-toolbelt/chase-cli/releases/latest) and open it. It
asks for the chse profile, and no account or password; set that profile's folder in a
terminal first. The bundled `chse` touches no keychain.

Any other MCP client that launches a local server can run `chse mcp --profile <NAME>`.
`CHSE_INBOX`, which 0.2's extension set, is no longer read: `chse mcp` refuses to start
while it is set (exit 2).

**Claude on the web and mobile.** claude.ai reaches tools through a remote connector, and
your files stay on your computer, so `chse` serves the same tools from your computer to a
connector you deploy into your own Cloudflare account:

```console
$ chse mcp --new-token            # once: a bearer token, saved in the keychain and printed for the Worker
$ chse mcp --http --port 8738 --profile <NAME>   # serve on 127.0.0.1 only
```

The connector, [cli-common's `connector/`](https://github.com/piekstra/cli-common/tree/main/connector#tools-from-your-computer-home-modules),
reaches that port through a Cloudflare Tunnel in your account; its README walks through
the tunnel, the VPC service, a launchd agent that keeps the server running, and the
`HOME_CHASE_TOKEN` secret, with the threat model. `--http` binds 127.0.0.1 only, refuses
to start without the token, refuses any request whose `Host` is not loopback or that
carries an `Origin`, and serves the read-only tools only. Your files stay on your
computer, but tool results do not: your transactions pass through Cloudflare and reach
Claude ([`SECURITY.md`](SECURITY.md)). While the computer sleeps, the tools answer that
it is offline.

After `chse self-update`, restart the server: a running one keeps the old code, and its
launchd agent restarts it only when it exits. Its start line names the version.

```console
$ launchctl kickstart -k gui/$(id -u)/com.piekstra.chse-mcp-http
```

`self-update` does not reach a Claude Desktop extension, which runs its own copy. Install
the new release's `.mcpb` too.

## Security

No Chase credential and no connection to Chase, so there is no bank login to leak. The
commands read files you point them at, or a profile's inbox, and the MCP tools read the
inbox of the profile the server was started with. chse never deletes, moves or changes a
file in an inbox; `profiles remove` forgets only the setting.
Two paths reach the network: `self-update`, to GitHub, and `mcp --http`, which listens on
127.0.0.1 for your own connector. `mcp --new-token` stores one keychain item, that
connector's bearer token. Every fixture in this repo is synthetic and enforced as such by
a test; no real transaction, merchant, balance, or account number has ever been committed.
See [`SECURITY.md`](SECURITY.md).

## Development

```sh
make verify    # fmt-check + clippy + test + smoke — the CI gate
make test
```

The whole suite is offline: no network, no keychain, no real account.
Contributor notes are in [`AGENTS.md`](AGENTS.md).

## Conformance note

`auth status` is the only `auth` subcommand. Per SPEC §1.2, a credential-free
CLI reports `required: false` / `method: "none"` so drivers need no special
case; `login`/`logout`/`set-credential` would be surface with nothing behind
it. They arrive with the first real session — see
[`docs/api.md` §2](docs/api.md).

## License

Copyright (C) 2026 piekstra. Licensed under the GNU Affero General Public
License, version 3 only (AGPL-3.0-only); see [LICENSE](LICENSE). Releases up to
and including v0.2.1 were published under MIT.
