# Vault Desktop

A replacement desktop interface for Bitwarden. Each account opens with one of two engines: `rbw`, which is fast and can make every change below; or `bw`, Bitwarden's own tool, which is read-only here. The demo uses synthetic data and resets when it restarts.

Not affiliated with Bitwarden. It is young software made for its owner: keep the official app installed, and try it on something unimportant first.

## Install

On Windows 11, with [Scoop](https://scoop.sh):

```powershell
scoop bucket add biker2000on https://github.com/biker2000on/scoop-bucket
scoop install biker2000on/vault-desktop
```

- Update with `scoop update vault-desktop` after quitting the app from its tray icon. Claude Code and browsers can stay open: they use a copy of `vault-agent.exe` in the app's data folder (`src-tauri/src/agents/home.rs`), which the app replaces when it starts. Setups made before 0.3.3 point into the app's folder and block updates until they are added again; Settings, Agent access says so and shows the commands.
- Vault data and settings are in `%APPDATA%` and `%LOCALAPPDATA%`, so updates keep them.
- Answering Windows passkey prompts needs developer mode in Windows Settings. Turn that feature off in the app before uninstalling.
- The read-only `bw` engine is optional and needs `scoop install bitwarden-cli`.

## Run from source

```powershell
git clone https://github.com/biker2000on/rbw ../rbw-windows   # the engine
pnpm install
pwsh scripts/release.ps1       # once: builds rbw and the two helper programs into src-tauri, and zips a release
pnpm tauri dev                 # native window
pnpm dev                       # same UI at http://127.0.0.1:1420
pnpm tauri build --no-bundle   # src-tauri/target/release/vault-desktop.exe
```

## Check

```powershell
pnpm test                              # folder, search and one-time code logic
node tests/walk.cjs <playwright path>  # demo flows; needs `pnpm dev` running
cargo test                             # in src-tauri: engine, against a stand-in client
pnpm tauri build --debug --no-bundle; node tests/live.cjs <playwright path>  # real-vault flows in the .exe, stand-in client
node tests/live-rbw.cjs <playwright path>  # same .exe with the real rbw, against ../rbw-windows/tests/server.cjs
node tests/live-edit.cjs <playwright path>  # same, with two accounts: editing, sharing, moving between vaults, collections
node tests/live-more.cjs <playwright path>  # same: items that ask again, files, Sends, password checks, import and export, aliases, starting with Windows
node tests/live-browser.cjs <playwright path>  # the browser extension in Playwright's Chromium; `cargo build` in agent-cli first
node tests/live-new.cjs <playwright path>  # same: quick search, Hello, typing, duplicates, archive, own servers. Clicks and types into a test window, so leave the mouse alone
node tests/live-firefox.cjs <playwright path>  # the extension in the installed Firefox, with a throwaway profile
node tests/live-sync.cjs <playwright path>  # same, with two accounts: folder sync between vaults
node tests/live-passkeys.cjs <playwright path>  # Windows passkey requests, with a client that plays Windows; build ../passkey-helper with `cargo build --bins --examples` first
node tests/native.cjs <playwright path>  # release .exe: copying and window buttons
```

The test copies of the app open off the screen and never take the focus. `$env:VAULT_DESKTOP_SHOW = '1'` puts them back in view. Only `live-new.cjs` shows something: the quick search box and the window it types into.

## Where things are

| Path | What |
| --- | --- |
| `src/lib/places.ts` | Flat Bitwarden names to a tree, and rename and move plans |
| `src/lib/search.ts` | Query syntax, matching, ranking |
| `src/lib/store.svelte.ts` | App state and every action |
| `src/lib/demo.ts` | The synthetic vaults |
| `src/components/` | Interface |
| `src/lib/live.ts` | The window's side of the Rust commands |
| `src-tauri/src/engine/` | `Backend` trait with the `bw` and `rbw` adapters |
| `src/lib/changes.ts` | Turns a change on screen into saved changes, and into undo |
| `src-tauri/rbw/` | Our Windows build of rbw. Rebuild it in `../rbw-windows` and copy both `.exe` files here |
| `passkey-helper/` | Small program that answers Windows' passkey prompts and asks the app. Rebuild with `cargo build --release`, then copy `vault-passkeys.exe`, the filled-in `AppxManifest.xml` from the same `target/release` folder (not the template) and `logo.png` to `src-tauri/passkeys/` |
| `src-tauri/src/passkeys.rs` | Finds the passkey, asks the window when a person has to choose, and signs |
| `src-tauri/src/package.rs` | Registers the helper's package with Windows |
| `src-tauri/src/pairs.rs` | Folder sync between two vaults: what to do (`plan`), doing it, checking it |
| `src/lib/generate.ts`, `words.ts` | Passwords, passphrases and usernames. The word list is the EFF's long list (CC BY 3.0 US) |
| `src-tauri/src/files.rs` | Attached files and Sends |
| `src-tauri/src/health.rs` | Weak, reused and leaked passwords |
| `src-tauri/src/portable.rs` | Import and export |
| `src-tauri/src/alias.rs` | Email aliases from addy.io, SimpleLogin, DuckDuckGo, Fastmail, Firefox Relay and Forward Email |
| `src-tauri/src/startup.rs` | Starting with Windows |
| `src-tauri/src/agents/browser.rs`, `browser-extension/` | Filling and saving logins in Chrome, Edge, Brave and Firefox |
| `src-tauri/src/quick.rs`, `src/Quick.svelte` | Quick search over other programs |
| `src-tauri/src/typing.rs`, `typer/` | Typing into other programs, and the helper for VMware machines |
| `src-tauri/src/hello.rs` | Unlocking with Windows Hello |
| `src-tauri/src/dupes.rs`, `update.rs` | Duplicate logins; the update notice |
| `src-tauri/src/tray.rs` | Tray icon, and closing to the tray |
| `src-tauri/src/vault.rs` | Holds decrypted items and masks hidden values before the window sees them |
| `src-tauri/src/clipboard.rs` | Keeps copies out of Win+V history and clears them later if unchanged |
| `tests/fake-bw.cjs` | Stand-in for the CLI with synthetic data |
| `scripts/release.ps1` | Builds and zips a release. The Scoop manifests are in [scoop-bucket](https://github.com/biker2000on/scoop-bucket) |

## Search

Words match name, username, website, location and notes. Filters: `in:home/network`, `type:card`, `user:`, `url:`, `vault:`, `has:code`, `is:shared`, `is:favorite`, `agent:yes`, `agent:no`, `agent:hello`, `agent:click`, `agent:noask`. The `agent:` ones follow what is shared under Settings, Agent access; nothing is written on the items. Quote values with spaces. Passwords, card numbers, authenticator keys and hidden fields are never searched.

**Ctrl+O** opens the selected login's website in the default browser, also from the Ctrl+K search. Only `http` and `https` addresses open (`src/lib/web.ts`, checked again in `open_website`); app ids and patterns saved as websites do not.

## How real vaults work

- With `rbw`, each account is its own profile (`%APPDATA%` and `%LOCALAPPDATA%\rbw-vault-desktop-<id>`) with a background agent holding the keys. The password goes in through standard input. Locking or quitting the app stops the agent. Closing the window only hides it in the tray (a setting), so vaults stay open until they lock when idle; if the app crashes, the agent locks itself within 10 minutes.
- Changes show at once, are saved, and the vault is then read again. If saving fails they are put back. Folder renames change every name or none.
- Editing sends only what changed. Rust compares the draft with the real values, so hidden ones the window never saw stay as they are, and everything else in the item (passkeys, files, website settings) is sent back untouched. A save is refused if the item changed elsewhere since it was opened. Old passwords go to the item's history.
- Moving to another vault or organization copies the items inside Rust, reads the copies back, compares them, and only then moves the originals to the trash. Attached files can't be copied, so those items can only be copied with the original kept.
- No undo: editing, sharing with an organization, deleting a collection, deleting forever.
- A new collection inside another opens to the same people. One at the top level opens only to you. A collection can't be deleted while items would be left in none.
- With `bw`, the app runs its own copy of one exact `bw` version, checked by SHA-256. It copies it from `scoop install bitwarden-cli`. To update, change `VERSION` and `SHA256` in `engine/bw.rs`. Scoop's copy is not run directly: its `bw-data` folder would override the per-account folders and mix accounts together.
- Each account has its own folder under `%LOCALAPPDATA%\local.vaultdesktop.prototype\vaults\accounts`. It holds only what `bw` stores, which is encrypted.
- The master password goes to `bw` in the child's environment, never its arguments, and is not kept.
- Decrypted items live in Rust memory. The window gets a marker instead of each hidden value and asks for one at a time. Copying never sends the value to the window. Notes and visible fields are sent in full.
- Locking drops the items and the session at once, and beats an unlock that is still running.
- Reads run in parallel on temporary copies of the encrypted data file, offline.

## Folder sync

Right-click a folder or collection and choose **Sync with another vault**. Settings, Folder sync lists the pairs.

- Runs while both vaults are open with `rbw`: after unlocking, after every change or sync, and every 10 minutes.
- Bitwarden limits how fast items can be saved. rbw waits as long as it is told and carries on, so large folders take a while.
- Two-way, subfolders included. A subfolder renamed on one side is made on the other and its items move there. The old, empty one stays.
- Both vaults are read again before anything is copied or trashed.
- The first run links items that are already identical, then ones with the same name and username. The rest is copied.
- Changed on one side: the other is updated. Changed on both: the newer one wins. Replaced passwords and hidden fields go to that item's history, but other replaced values are gone.
- Trashed on one side: the copy goes to the trash, unless it was edited since. Five or more at once, or an item that is gone without having been in the trash, waits for a person.
- Moved out of the folder on one side: both copies stay and stop syncing until it is moved back.
- Not copied: attached files, favorite marks, older passwords already in the history of an updated item. Items that ask for the master password again, hide their password or are view-only are skipped.
- A missing folder is an error, never a reason to delete.
- `folder-sync.json` holds ids, dates and hashed subfolder names. It belongs to this computer, so syncing the same pair from two computers at the same moment could make doubles.

## Agent access
Agents use keys and logins without being given one. `agent-cli` (`vault-agent.exe`) only passes requests over a named pipe; the app (`src-tauri/src/agents.rs` and `agents/`) does everything that needs the secret.

- `find`: names, usernames, websites and field names, only from folders the person shared, or single items shared by themselves.
- `request`: the app sends one web request. Redirects are not followed. Approval is per website.
- `connect`: a bridge from stdin to an MCP server on the web, for servers with sessions (2025) and without (2026-07-28).
- `run`: starts a program with the key in its environment, for MCP servers that are local programs. Approval is for the exact file, arguments, folder and variables. It uses the app's environment, not the agent's, and ends with the agent.
- `login`: fills in a login page in a separate Chrome or Edge profile per item, only on the item's own websites, then gives the agent the browser's CDP address.
- `names`, `import`, `switch` (`agents/keys.rs`): move keys out of `.env` files and MCP settings. The app reads the file; the agent gets names and references. Saved keys are read back and compared, and items are never overwritten. Before saving, the app compares every key with all open vaults, whatever the item is called or wherever it is: passwords, notes and extra fields. One that is there already is used from that item, which is then shared with agents, unless the person asks for a new copy. The same key twice in a file is saved once. Locked vaults can't be looked through, and the window says so. `switch` rewrites only the chosen servers, leaves the rest of the file byte for byte, and keeps the old file in `agent-backups` in the app's data folder. That backup holds the keys in plain text until the person has it deleted. Not covered yet: `switch` for keys inside a command's arguments, SSE servers, and servers with more than one key on the web.
- `move`, `clean` (`agents/keys/bulk.rs`): the same for many `.env` files with one question. `move` saves the keys, reads them back, and writes a `fnox.toml` beside each file. Files side by side share one: `.env` is the main list, and `.env.test` becomes the profile `test` where its keys differ. New files get `root = true`, so a project never picks up keys from the folder above. `clean` reads the vaults from Bitwarden again, and deletes only lines whose value is in the item that `fnox.toml` names. For old copies (`.env.bak`) any item will do. It keeps no copy, leaves everything else in the file byte for byte, and reports what it left and why.
- `mcp`: the MCP server with `find_secrets`, `http_request`, `web_login`, `list_key_names`, `import_keys`, `switch_mcp_settings`, `move_env_files` and `remove_moved_keys`.

What is shared is kept in a personal note called "Vault Desktop settings" in each vault, so every computer has the same list (`agents/shared.rs`). Changes from two computers are merged. Agents never see that note, a note from an organization is ignored, and deleting it stops all sharing in that vault. Turning agents on, approvals and history stay on each computer, because approvals name programs on that computer. Accounts opened with `bw` can read the list but not change it.

Approvals are once, until the vault locks, or always, and each is confirmed with Windows Hello where the PC has it. Each shared folder, collection or item can be set to **Ask, with Windows Hello** (the default), **Ask, one click** or **Don't ask**. The closest choice counts: the item before its folder, an inner folder before the one around it. Asking less takes Windows Hello. The choice is in the same note as the list, and is only read from there, because agents can't see that note but could change a file. **Don't ask** lets any agent on the PC use those keys with any program or website while the vault is unlocked. Printing a key and saving new keys are still asked. So is a virtual machine, with one click, until **Don't ask for ... either** is turned on for that machine. That switch takes Windows Hello and stays on this PC. An "always" rule carries a code that takes the secret itself to work out, so editing `agents.json` can't add one, and a changed password ends it.
- Settings, Agent access lists every item agents can reach, under the folder that shares it. Several can be selected and changed or taken off the list at once, with one Windows Hello. A selected folder is changed as a whole, along with its exceptions; a selected item in a folder gets a choice of its own. The note in Bitwarden has room for about 70 such items, so whole folders are better for many.

What it does not stop:
- A program that gets a key through `run` can do anything with it. If the agent can edit that program or script, "always" also covers its edits.
- Blanking catches the key as it is and in common encodings, not one that was scrambled on purpose.
- Another program running as the same Windows user could read the memory of a program that holds a key, or watch the browser during a login.
- MCP servers that are already running keep their key when the vault locks. Stop them under Settings, Agent access.
- The login helper can't tell a wrong password page from a signed-in page if the site shows no fields. Frames and CAPTCHAs are left to the person.

### fnox

[fnox](https://fnox.jdx.dev) puts keys in the environment of commands, from a `fnox.toml` that only holds references and can go in git. `agent-cli/provider.lua` is its plugin for Vault Desktop. `vault-agent fnox-setup` adds it to fnox's global settings as the provider `vault-desktop`, once per computer.

```toml
[secrets]
API_KEY = { provider = "vault-desktop", value = "ITEM-ID/password", if_missing = "error" }
```

- The reference is in an item's menu, **Copy fnox reference**. It has no account in it, so it works on every computer. The item has to be shared with agents. Without `if_missing = "error"`, fnox runs the command without the key when it can't get it.
- **A person** runs fnox as usual. The app shows the exact command and folder, read from the fnox process itself. Commands that print keys (`get`, `export`, shell integration) can only be allowed once.
- **An agent** that runs fnox is refused, because fnox would show it the keys. It uses `vault-agent fnox -- COMMAND` instead: the app asks fnox which references the folder needs, gets the person's yes for the command and those keys, and only then starts fnox, with the keys hidden in the output.
- `vault-agent switch .env NAME=REFERENCE` writes a `fnox.toml` beside a `.env` file, after `import`. The `.env` file is not changed.
- fnox's daemon is told not to keep these keys (`daemon_cache = false`).

Agents are recognised by the programs that started fnox (`agents/fnox.rs`, `AGENTS`). An agent that cuts that link, or one that isn't on the list, looks like a person. The question still comes, so only allow a command you just typed. A terminal inside an agent's app, such as Claude's, counts as the agent.

Test: `node tests/live-fnox.cjs <playwright path> <folder with fnox.exe>`.

Build: `cargo build --release` in `agent-cli`, then copy `vault-agent.exe` and `provider.lua` to `src-tauri/agent/`. Test: `cargo build` in `agent-cli`, a debug build of the app, then `node tests/live-agents.cjs <playwright path>`. `node tests/live-agent-sync.cjs <playwright path>` plays two computers with one account. Run at most two desktop suites at a time.

## Virtual machines

Claude and fnox in a VMware virtual machine can use the vaults on the host PC. Under **Settings > Virtual machines**, add the machine, then run the command it shows inside the machine and pick what it may use.

- Only `vault-agent` goes in the machine (`scoop install biker2000on/vault-agent`), not the app or a vault. It uses VMware's own channel to the host, not the network, and needs VMware Tools.
- Everything on that channel is encrypted with a key that only the machine and this PC hold (Noise, `NNpsk0`). Windows protects it on both sides. A copy of a paired machine has the key too, so pair after cloning.
- A machine can only use what you picked for it, and only while agents may use that at all. Approvals never carry over between machines.
- A program that needs a key gets the real one inside the machine, and the host has to believe what the machine says it runs. That's why a program there can be allowed until the vault locks, but not for good.
- `http_request` and `connect` are sent from the host, so the key stays there. They can't reach what only the machine can, such as a client's network behind a VPN. Use `run` for that.
- Importing keys and signing in to websites only works on the host.
- **Stop** and quitting the app ask the machine to end the program. If the line is broken at that moment, the program keeps running.

## Not done yet

- Editing items whose password the organization hides.
- Two-step login with a passkey or Duo.
- Sends for named email addresses are listed but can't be made or changed.
- A signed Firefox extension. Until then Firefox drops it when it closes.

## Quick search and typing

- **Ctrl+Shift+Space** (Settings changes it) opens a small search box over any program (`src/Quick.svelte`, `src-tauri/src/quick.rs`). Enter copies the password, Ctrl+Enter the username, Alt+Enter the code. It gets names, usernames, websites and places, never a hidden value, and is emptied when it closes.
- **Ctrl+T** there types the password into the window that was in front, Alt+T the username, Ctrl+Shift+T the username, a Tab and the password. From an item's menu, the app steps aside and types where the next click goes; Esc cancels. This is for remote consoles and windows that block pasting, after the idea of [ClickPaste](https://github.com/Collective-Software/ClickPaste).
- Typing stops when another window comes to the front. Windows doesn't let it type into programs that run as administrator.
- **VMware machines** need `vault-typer.exe` (`typer/`). A machine's screen belongs to `vmware-vmx.exe`, which runs as the system, so Windows hides clicks on it from ordinary programs and drops their keys while reporting them as sent. **Settings > Quick search and typing > Type into VMware machines** copies the helper to `Program Files\Vault Desktop`, signs it with a certificate made on that PC, trusts the certificate there and deletes its key, all after one administrator prompt. That gives the helper Windows' accessibility right (`uiAccess`). It gets the text only after the click, and types only into ordinary programs and VMware's own `vmware-vmx.exe` in Program Files, not into other administrator programs. Turn it off before uninstalling, which removes the helper and the certificate.
- Any program on the PC can start the helper, and so could type into a machine. It can't get anything out of a vault that way.

## Unlocking with Windows Hello

Off until it is turned on for a vault, with the master password. The app then keeps that vault's key, not the password, in its data folder: encrypted with a key made from a signature that Windows Hello only gives after a face, finger or PIN check, and once more for the Windows account. Whoever knows the Windows PIN can open the vault. Changing the master password ends it. Items that ask for the master password again still do.

## Own servers

Any server that speaks Bitwarden's protocol works, by its address, with `rbw` or `bw`. It has to use `https`, except on the same computer, and Windows has to trust its certificate.

## Archive and duplicates

- Archived items stay in the vault but out of lists, searches, browser filling and passkeys. Bitwarden needs Premium for it.
- **Find duplicates** (Settings) groups logins with the same username and website in one vault. Merging gives the kept one the others' notes, websites, fields and one-time code, puts their passwords in its history, and only then moves them to the trash. Select logins in the list and choose **Merge** to do the same for ones with different usernames; the other username becomes a field.

## Updates

Once a day the app asks GitHub for the latest version and shows a notice. It installs nothing. Settings turns it off.

## Items that ask for the master password again

They open with the master password, one at a time, and close when another item is chosen, after a change, or when the vault locks. Their hidden values are only decrypted then. Agents, passkeys, folder sync and browser filling never use them.

## Files and Sends

- Bitwarden stores files only for accounts with Premium or a paid organization. Files are encrypted by rbw before they leave the computer. Files stored in Bitwarden's oldest format can't be opened here.
- A free account can send text, up to 687 bytes. File Sends need Premium. A Send's link opens it for anyone, so set a password for anything that matters.

## Password checks

Weak (zxcvbn, below 3 of 4), reused, and websites saved with `http` are worked out on the computer. Leaks are only looked up on request, at [Have I Been Pwned](https://haveibeenpwned.com/Passwords): it gets the first 5 of 40 characters of each password's SHA-1 fingerprint.

## Import and export

- Export: Bitwarden's JSON with a password, plain JSON, or CSV (logins and notes). Personal items only, without files, Sends and trash. It always asks for the master password.
- Import: those same files, and CSV from Chrome, Edge, Firefox, 1Password, LastPass, KeePass and Dashlane. Columns the app doesn't know become hidden fields. Items that are already there word for word are left out unless asked for. Exports locked to one Bitwarden account can't be read.

## Browser filling

Settings, Browser filling writes the extension to the app's data folder and registers `vault-agent.exe` as its native messaging host, for this Windows user. The person loads the folder once per browser in developer mode and connects it, confirmed with Windows Hello.

- Alt+Shift+V or a click on the extension lists the logins saved for the page's website. A click or Enter fills one. Nothing is filled by itself.
- Ctrl+Shift+L fills the login used last on the website, and the next one when pressed again within 5 seconds, like Bitwarden. Chrome doesn't give those keys to an extension by itself, so the person sets them once under `chrome://extensions/shortcuts`; the popup says so until then.
- The number on the extension's button is how many logins fit the page. For it, the extension sends the address of the page in front to the app on this PC, which answers with a number only. It is asked again when a page loads, or the tab or window comes to the front.
- Matching follows Bitwarden's rules: base domain (public suffix list) unless the item says host, starts with, exact or never. Regular expressions are not supported and never match. A login saved with `https` is not offered on an `http` page.
- The extension can see the addresses of tabs, but only gets into the page it was opened on. The app matches the website again before it hands over a password, and the script checks the page's origin before filling, so frames from other websites get nothing.
- Saving: opened on a page with a typed password, the extension offers to save it as a new login or as an existing one's new password. The old password goes to the item's history.
- **Offer to save logins I type** is off by default. It asks the browser for access to every website, and then remembers a sign-in for up to 5 minutes, in the browser's memory only, until the person answers. The app is asked whether the login is new; it answers without sending any password back.
- Firefox needs its own folder and only loads it temporarily, through `about:debugging`, because Mozilla hasn't signed it.
- Each browser profile has a random key of its own; the app keeps only its SHA-256. The app answers only its own helper, started by a browser that no other program steers.
- Once filled, the page and other extensions can read the login, like with any password manager. An agent that controls your browser could too.

## Starting with Windows

Off by default. It adds one entry to the current user's `Run` key and starts in the tray, with all vaults locked.

## Passkeys for Windows

Settings, "Answer Windows passkey prompts" makes the app a passkey provider in Windows 11.

- Windows only accepts a provider with a package identity, and it closes a running app that has one when a request comes in. So the identity belongs to `vault-passkeys.exe`, and the app stays a normal program. The helper starts the app through Explorer when it is closed, because its own children would share its package.
- The package is unsigned, so Windows must be in developer mode. Registering needs no admin rights. It points at a copy of the helper in the app's data folder, which each new version updates, because Windows refuses to follow Scoop's `current` link. If Windows still uses the helper of another copy of the app, Settings says so and can fix it.
- The helper checks Windows' signature on each request and on the Windows Hello answer. It never gets a private key. The app fetches a key from rbw for one signature and wipes it.
- A login's details list its passkeys, and each can be deleted there. That can't be undone, and the website is not told.
- Helper and app talk over a named pipe. The app only answers its own copy of the helper.
- While the option is on, Windows keeps the websites, usernames, entry names and vault names of the passkeys, so that two with one username can be told apart. `passkeys.json` holds only which account has which passkey id, so a prompt can ask for the right locked vault.
- Not supported: vaults opened with `bw`, items that ask for the master password again or hide their password, keys other than ES256, and the PRF extension.
- Test builds use another package name and accept unsigned requests from the test client. Release builds have that code compiled out.

## License

MIT, see [LICENSE](LICENSE).
