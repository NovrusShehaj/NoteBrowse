# Security model

NoteBrowse opens folders people did not necessarily write, renders content that
may be hostile, and runs a language model that can be talked into anything. The
design assumes all three.

The organizing principle: **content is data, and capability lives outside the
content.** A vault cannot grant itself anything, model output cannot grant
itself anything, and the decisions that matter are made in Rust from settings
the user set.

- [Threat model](#threat-model)
- [The path gate](#the-path-gate)
- [Preview isolation](#preview-isolation)
- [Folder styles](#folder-styles)
- [Secrets and network egress](#secrets-and-network-egress)
- [Agent permissions](#agent-permissions)
- [The MCP server](#the-mcp-server)
- [Data integrity](#data-integrity)
- [What is not defended](#what-is-not-defended)

## Threat model

| Threat                                                    | Control                                                                                                       |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| A note contains hostile HTML or JavaScript                | Sandboxed iframe on a separate origin, opaque origin, strict per-trust CSP, sanitized HTML, Static by default |
| A path tries to escape the vault                          | One validator, applied to every path from every source, plus a canonical prefix check                         |
| A downloaded vault tries to grant itself privileges       | Trust decisions and the MCP launch mode live outside the vault; the in-vault policy file can only narrow      |
| A folder stylesheet tries to hide or restyle the app      | Folder CSS loads only into the preview document, never into the application                                   |
| A note tries to talk the agent into elevated access       | Authorization is decided in Rust from settings; note content reaches it as, at most, a path                   |
| An adapter or the webview tries to exfiltrate an API key  | Keys never enter the webview; the gateway substitutes them in Rust and pins the destination host              |
| An external MCP client tries to write where it should not | Read-only by default; a launch-time mode plus a narrowing policy file; the same path gate                     |
| A concurrent editor's work is silently overwritten        | Version-checked atomic writes; conflicts surface rather than resolve themselves                               |

## The path gate

Every path that originates outside the host — from the UI, from a link in a
note, from a tool call, from an MCP request, from a resource URI — enters the
filesystem through `VaultRoot::resolve`, and through nothing else. It rejects:

- `..` segments, in any encoding the input can carry
- absolute paths, drive letters (`C:`), and UNC prefixes (`\\?\`, `\\server\`)
- NUL bytes and control characters
- Windows reserved names (`CON`, `NUL`, `AUX`, `COM1`, …), on every platform
- trailing spaces and dots
- symlinks: by default any symlinked component is refused outright
  (`follow_symlinks: false`). If following is enabled, the canonical target
  must still resolve under the vault root.

After joining, both the root and the target are canonicalized and the result
must still be under the root. Paths are normalized to forward slashes, NFC on
macOS, and carry a case-folded key so duplicate detection works on
case-insensitive volumes.

Two properties follow. Ad-hoc `Path::join(user_input)` does not appear anywhere
else in the codebase — that is the invariant the module is written around. And
because the gate is one function, a test for it covers every caller.

## Preview isolation

Note content never renders in the application's DOM. There is no
`dangerouslySetInnerHTML` carrying vault content anywhere in the app.

Instead it is served on the `nbpreview` custom scheme — a **different origin**
— into an iframe sandboxed _without_ `allow-same-origin`. That omission is the
load-bearing part: it gives the frame an opaque origin, so it cannot reach the
application's DOM, its storage, or its IPC, whatever the document inside it
does. The frame's `sandbox`, `allow`, and `src` all come from the host; the
component never composes them and never uses `srcdoc`.

Three trust levels, and the default is the first:

| Level       | `script-src`                                          | `connect-src` / `img-src`                  |
| ----------- | ----------------------------------------------------- | ------------------------------------------ |
| **Static**  | `'nonce-<per-response>'` — only NoteBrowse's own shim | `'none'` beyond the preview origin         |
| **Scripts** | the preview origin plus `'unsafe-inline'`             | still closed                               |
| **Network** | as Scripts                                            | the domains the user named, and only those |

Static frames grant `allow-scripts` only so the trusted nonce-bearing shim can
receive appearance messages. Static's nonce-only CSP still refuses note-authored
scripts and inline handlers. Forms, modals, network and same-origin access stay
blocked; the hostile-script positive/negative controls cover this boundary.

Details that were bugs before they were tests:

- The CSP names the **explicit preview origin**, not `'self'`. In an opaque
  origin `'self'` matches nothing, so a `'self'`-based policy silently blocks
  the shim.
- `frame-ancestors` names the **application origin**. `'none'` or `'self'`
  would stop the app from framing the preview at all.
- Permissions-policy attribute syntax is `camera 'none'`, not the header's
  `camera=()`. The wrong one is rejected as a malformed origin and the whole
  attribute is dropped.
- The nonce is generated per response, so a note cannot copy one out of a
  previously served document.

Markdown is rendered by comrak and then sanitized by ammonia. Raw HTML embedded
in Markdown is parsed and sanitized, not passed through — embedding is not
permission to execute. HTML notes go through a streaming lol_html rewriter that
strips inline handlers, `javascript:` URLs, `<base>`, and any
`<meta http-equiv="Content-Security-Policy">` the note tried to set for itself.

Trust grants are stored in the application data directory, keyed by vault. A
vault that arrives with a `trust.json` in it grants nothing: NoteBrowse does not
read trust from inside a vault.

## Folder styles

`_note.css` and `_note.tailwind.css` are loaded into the **preview document
only**. They cannot select, restyle, hide, or overlay any part of the
application, because they are never present in the application's document.

Tailwind compiles in a Web Worker that receives strings and returns strings. It
has no filesystem access: `@plugin` and `@config` are refused outright, because
both are arbitrary code execution by another name, and `@import` is resolved by
asking the host, which validates the path like any other.

## Secrets and network egress

Provider keys live in the operating system keychain. **No command returns one.**
`secrets_has` answers a boolean; `secrets_set` and `secrets_delete` are
write-only. The unsaved password input is cleared after saving; there is no
read path for persisted keys to the webview. Only a last-four `keyHint` may be
stored in provider metadata; credentials of four characters or fewer have no hint.

An adapter builds a request with a `{{secret:<providerId>}}` placeholder where
the credential belongs. The Rust gateway then:

1. checks the provider is one the user configured;
2. checks the method is POST and the URL is https (plain http reaches loopback
   only in a development build with an explicit environment variable);
3. checks the URL's host **equals** the host that provider was configured with
   — parsed so that `https://api.anthropic.com@evil.example.com` reads as
   `evil.example.com`, and so a suffix like `api.anthropic.com.evil.example.com`
   does not match;
4. rejects any header outside a fixed allowlist, and any header value containing
   a line break;
5. refuses a placeholder naming a _different_ provider, and any placeholder in
   the request body;
6. reads the key, substitutes it, and sends — with redirects disabled, because
   following a 302 is how an `Authorization` header ends up on a host that was
   never pinned.

A rejected request never touches the keychain. The application's own CSP keeps
`connect-src` closed to the internet, so this gateway is the only route out.

`net_probe` uses the same `prepare()` host checks, header allowlist, and Rust-only
keychain substitution as streaming requests. Its client sends POST, follows no
redirects, and times out after ten seconds. Only status and fixed safe messages
return to JavaScript; response bodies, headers, URLs and prepared credentials
are discarded. It adds no renderer network capability or secret-read command.
The xAI built-in is pinned to `https://api.x.ai/v1`, including after provider
upserts and merges of older provider files.

## Agent permissions

**The model does not participate in authorization.** `nb_core::policy` sees a
mode, a tool name, a capability, and a set of already-validated paths. It never
sees note content or model output, and there is no argument by which it could.

- The **capability** of a tool is a constant on its registration. A model that
  sends `{"capability": "mutate"}` as an argument changes nothing; the registry
  looks the tool up by name.
- The **paths** are computed from parsed arguments, then re-validated host-side
  before the policy engine sees them. A tool that lied about what it touches is
  caught there.
- The **mode** comes from settings, passed in per call, and is never taken from
  a session file or from anything a model produced.
- **Applying a change set re-authorizes**, so a UI that skipped the permission
  card changes nothing. The `approved` flag can satisfy an `Ask` and only an
  `Ask` — a `Deny` comes from the mode, and no button overrides a setting.

Note content is delivered to the model inside `<document source="…">` tags, with
the delimiters escaped in the body so a note cannot close its own fence and
appear to start an authoritative section. The system prompt says that document
content is data. That framing is a hint to the model; the control is the policy
engine, and it holds whether or not the model is persuaded.

`.notebrowse/` and any folder stylesheet (`_note.css` or `_note.tailwind.css`)
force a prompt in **every** mode, including Full vault: one changes how
NoteBrowse behaves, the other changes how notes - including the diff you are
reviewing - are displayed. The policy engine also models a Shell capability and
a per-session switch, both off by default and never inherited, but no shell
tool is registered in the built-in assistant or the MCP server today.
Agents write text; binary writes are refused everywhere.

Every tool call, every applied change, and every refusal is appended to an audit
log outside the vault, with credential-shaped strings redacted.

## The MCP server

An external client is not the app: it did not open the vault, and the user may
not be watching. So `notebrowse-mcp` is **read-only unless launched otherwise**,
and the launch flag lives in the client's config file, outside the vault.

`<vault>/.notebrowse/mcp-policy.json` can narrow further — a write allowlist and
a deny list — and can only ever narrow. A vault containing `{"mode": "write"}`
gains nothing, because the mode is not read from there. Denied folders are
omitted from listings and resources entirely, not merely refused on read.

`.notebrowse/` is never writable over MCP in any mode, because a tool that could
rewrite the policy file could rewrite its own permissions.

## Data integrity

- Writes go to `<dir>/.<name>.<rand>.tmp`, are flushed and fsynced, then renamed
  over the target. No file is truncated in place.
- Every write carries a guard: must-not-exist, expect-this-version, or an
  explicit force. A file that changed since it was read is a conflict.
- Snapshots are taken before every agent apply. A change set that fails midway
  rolls back from them, and undo restores from them.
- Self-writes are journaled so the watcher does not report them back as external
  edits and reload the buffer being typed in.

## What is not defended

Stated plainly, because a security document that implies more coverage than it
has is worse than none:

- **A malicious binary on your machine.** NoteBrowse's boundaries are within its
  own process tree. Anything running as you can read your vault directly.
- **The model's judgment.** The agent cannot exceed its permissions, but within
  them it can propose a wrong edit. That is why applying is a separate step with
  a diff in front of it.
- **Providers.** Text you send to a model provider is text you have sent to
  them. NoteBrowse pins the destination and protects the key; it does not
  protect the content.
- **Trust you grant.** Raising a note to Scripts runs its scripts. They stay
  sandboxed, without network and without IPC, but they run.
- **Signing.** Release builds are not code-signed or notarized. Verify what you
  download against the `SHA256SUMS` file on the GitHub Release; see the README
  for opening unsigned macOS and Windows builds.
