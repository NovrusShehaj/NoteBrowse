# Security policy

NoteBrowse renders untrusted note content and runs a permissioned AI agent
against your files, so security reports are taken seriously.

## Reporting a vulnerability

**Please do not open a public issue.** Use GitHub's private vulnerability
reporting:

<https://github.com/NovrusShehaj/NoteBrowse/security/advisories/new>

Please include:

- a description of the issue and its impact;
- the affected version/commit and operating system;
- reproduction steps or a proof of concept;
- any suggested fix or mitigation, if you have one.

You can expect an acknowledgement within a few days. Please allow time for a
fix to be prepared before public disclosure.

## Supported versions

NoteBrowse is pre-release (`0.1.x`). Security fixes land on `main` and in the
latest tagged release. Older builds are not normally patched.

## Scope

In scope (see [`docs/security-model.md`](docs/security-model.md) for the full
model):

- preview sandbox escapes, CSP bypasses, or sanitizer bypasses;
- path traversal, symlink escape, or any read/write outside the vault through
  NoteBrowse;
- reading provider keys from the webview, logs, vault, or MCP responses;
- agent permission bypasses, or changes applied without review/authorisation;
- MCP access beyond the launch mode and vault policy;
- silent overwrite or loss of user files.

Out of scope:

- a malicious local process or binary running with your user privileges;
- note content you choose to send to a configured model provider;
- the documented signing/notarisation gap in pre-release builds;
- vulnerabilities in dependencies with no reachable path through NoteBrowse
  (please still report them if unsure — we would rather triage than miss it).

`docs/security-model.md` also states plainly what NoteBrowse does **not**
defend against.
