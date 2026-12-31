# Troubleshooting

## macOS says NoteBrowse is damaged or cannot be opened

The release builds are not notarised. On macOS 15 Sequoia and later, try to
open the app once, then use **System Settings → Privacy & Security → Open
Anyway**. On earlier macOS, Control-click the app and choose **Open**. You can
also remove the quarantine flag after you have checked `SHA256SUMS`:

```bash
xattr -dr com.apple.quarantine /Applications/NoteBrowse.app
```

See [Opening unsigned builds](../README.md#opening-unsigned-builds). Do not
disable Gatekeeper.

## Windows SmartScreen or Smart App Control blocks the installer

The installers are not code-signed. On SmartScreen, choose **More info** then
**Run anyway**. If the downloaded file is blocked, open Properties and check
**Unblock**. Compare the file's SHA-256 against `SHA256SUMS` on the GitHub
Release before you run it. See
[Opening unsigned builds](../README.md#opening-unsigned-builds).

## The window is blank

Run with `NB_DEVTOOLS=1` and open the console. If you launched
`target/debug/notebrowse-app` directly on macOS, that is the cause: the raw
binary is not an app bundle and the webview cannot find the frontend assets. Use
`pnpm dev` or a built `.app`.

## A note's preview is empty or unstyled

- **The note has a front-matter error.** A malformed YAML block does not hide
  the note, but it does show a diagnostic in the status bar. Fix or remove the
  block.
- **Folder styles have not compiled.** The Tailwind compile runs in a worker;
  the styles chip in the status bar shows its state and any diagnostics. Run
  _Clear the compiled style cache_ from the command palette to force a rebuild.
- **The note opted out.** `notebrowse: { styles: false }` in front matter turns
  folder styling off for that note.

## Scripts in my HTML note do not run

That is the default, and it is deliberate. Notes render at the **Static** trust
level, where scripts do not run and external resources are blocked. Use the
shield in the status bar to raise the level for that note or its folder.

Trust is stored outside the vault, so it does not travel with a folder you share
or sync — deliberately, so a vault cannot arrive pre-trusted.

## The assistant says it has no API key

**Settings → AI**. Keys go into your operating system's keychain. If saving
fails:

- **Linux** needs a Secret Service provider running (GNOME Keyring, KWallet).
  Without one, the keychain is genuinely unavailable and NoteBrowse will say so
  rather than falling back to a file.
- **macOS** may prompt for keychain access on first use.

NoteBrowse cannot show you a key you have already saved — there is no command
that returns one. Paste a new key to replace it.

## The assistant refuses to change a file

Check the permission mode in the assistant panel. In **Read only** nothing
applies. In **Ask before edits** — the default — every change shows a card
first.

Two kinds of path always ask, in every mode including Full vault: anything
under `.notebrowse/`, and any folder stylesheet (`_note.css` or
`_note.tailwind.css`). That is not a bug. The first changes how NoteBrowse
behaves; the second changes how notes, including the diff you are reviewing,
are displayed.

If a refusal says the mode is the reason, no button will override it — change
the mode.

## "This note changed on disk"

Something edited the file after your editor loaded it: another program, an
agent, a sync client. NoteBrowse refuses to overwrite silently and offers you
the choice. If you keep yours, the version on disk is still in the snapshot
store.

## Search finds nothing, or finds stale results

Run _Rebuild the search index_ from the command palette. The index is a cache in
the application's cache directory; deleting it costs a rescan and nothing else.

A vault past the lazy threshold indexes in the background — the status bar shows
progress, and search improves as it completes.

## An MCP client cannot see the server

1. Check the binary works on its own: `notebrowse-mcp --describe` prints its
   tool surface as JSON. If that fails, the problem is the binary or its path,
   not the client.
2. Use an **absolute** path to the vault. A relative one resolves against
   whatever directory the client happened to launch from.
3. Check your client's current documentation for the exact flag syntax. A config
   copied from a blog post is the usual cause.
4. Logs go to **stderr**; stdout carries the protocol. Most clients have a way
   to show a server's stderr. `NB_MCP_LOG=debug` makes it verbose.

## An MCP client cannot write

It is read-only by default. Add `--mode write` to the server's arguments in your
client's config.

If it still refuses, check `<vault>/.notebrowse/mcp-policy.json` — an
`allowWrite` list confines writes to those folders, and a `deny` list overrides
everything. Note that `.notebrowse/` is never writable over MCP in any mode.

## The app feels slow on a large vault

- Past a few thousand files the explorer fetches directories on demand rather
  than walking the tree; that is expected and is what keeps opening fast.
- The first index of a large vault takes a while. The status bar shows progress
  and search works on what has been indexed so far.
- Add ignore patterns for anything that is not notes — `node_modules`, build
  output, large asset folders — in the vault's workspace settings.

## Reporting a problem

`app_log` writes to a log file in the application data directory. Include the
relevant lines, your platform, and what you were doing. For anything that looks
like a security issue, please open a private advisory rather than a public
issue.
