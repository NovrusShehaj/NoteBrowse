# Vault format

A NoteBrowse vault is a folder. There is no database, no index file you must
keep, and no format that only NoteBrowse can read. Everything below describes
conventions, not requirements: a folder of `.md` files with none of it is a
perfectly good vault.

This document exists so an agent or a script can be pointed at one link and know
how to behave.

## Layout

```
MyVault/
  AGENTS.md              optional; instructions for coding agents
  Roadmap.md             a note
  _note.css              styles every note in this folder and below
  Projects/
    _note.tailwind.css   a Tailwind v4 entry point, same scope
    Apollo.md
    diagram.png          an attachment, referenced relatively
  .notebrowse/           NoteBrowse's own state — do not edit
    workspace.json
    mcp-policy.json      (optional; narrows what MCP clients may do)
```

Everything except `.notebrowse/` is yours.

## Notes

| Extension          | Rendered as                                                                    |
| ------------------ | ------------------------------------------------------------------------------ |
| `.md`, `.markdown` | CommonMark + GFM: tables, task lists, strikethrough, footnotes, autolinks      |
| `.html`, `.htm`    | HTML, sanitized (see [Trust](#trust))                                          |
| anything else      | Not rendered; served to the preview as an attachment, indexed by filename only |

Files are read and written as UTF-8. NoteBrowse normalizes line endings to LF
for editing and **writes back whatever the file had** — a CRLF file stays CRLF,
and a byte-order mark is preserved.

## Front matter

Optional YAML between `---` fences, at the very top of the file:

```markdown
---
title: The Apollo Project
tags: [work, active]
aliases: [Apollo, Project A]
---

# The Apollo Project
```

`title`, `tags`, and `aliases` are understood. Every other key is preserved
byte-for-byte; NoteBrowse never rewrites front matter it does not understand.

Front matter that is present but malformed does not hide the note: the body
still renders, and the app shows a diagnostic.

## Links

Both forms work, and both are indexed for backlinks.

```markdown
[Relative Markdown link](Projects/Apollo.md)
[[Apollo]]
[[Projects/Apollo|shown as this]]
![[diagram.png]]
```

A link resolves in this order:

1. The exact vault-relative path, relative to the linking note's folder.
2. The same, with `.md` appended.
3. The same two, relative to the vault root.
4. **Wikilinks and embeds only:** a file anywhere in the vault whose basename
   matches. When more than one matches, the first in sorted order wins and the
   app marks the link ambiguous.

A relative Markdown link that misses is a broken link, not an invitation to
search the vault — only wikilinks get step 4.

**Writing new notes:** prefer relative Markdown links. They resolve in every
other Markdown tool as well.

## Tags

`#tag` anywhere in the body, or a `tags:` list in front matter. Both feed the
same tag index. A `#` inside a code span, a fenced block, or a URL fragment is
not a tag.

## Folder styles

A folder may contain either or both:

- **`_note.css`** — plain CSS, applied to notes in that folder and below.
- **`_note.tailwind.css`** — a Tailwind v4 entry point (`@import "tailwindcss";`
  plus your own rules), compiled by NoteBrowse against the class names the notes
  actually use.

They cascade root-first, so a deeper folder's rules override a shallower one's.
A note opts out entirely with `notebrowse: { styles: false }` in its front
matter.

These stylesheets are loaded **only into the preview**, which is a sandboxed
frame on a separate origin. A stylesheet in a vault cannot restyle, hide, or
overlay any part of the NoteBrowse interface.

## Trust

Note content renders in an iframe with an opaque origin, under a Content
Security Policy chosen by the trust level. There are three, and the default is
the first:

| Level       | Scripts | Network             | Notes                                                                           |
| ----------- | ------- | ------------------- | ------------------------------------------------------------------------------- |
| **Static**  | no      | no                  | The default for every note. Inline handlers and `javascript:` URLs are removed. |
| **Scripts** | yes     | no                  | Opt-in, per note or per folder.                                                 |
| **Network** | yes     | listed domains only | Opt-in, with the domains named explicitly.                                      |

Trust decisions are stored **outside the vault**, in NoteBrowse's application
data. Nothing inside a vault can raise its own trust level — a vault you
downloaded renders exactly as inertly as one you wrote.

Practical consequence for anything generating notes: **write notes that read
correctly with no scripts and no external resources.** An HTML note with a
`<script>` is not an error, but it does nothing until a human decides otherwise.

## `.notebrowse/`

| File              | What it is                                              |
| ----------------- | ------------------------------------------------------- |
| `workspace.json`  | Ignore patterns, whether ignored files are shown        |
| `mcp-policy.json` | Optional; narrows what an MCP client may read and write |

Trust grants are **not** stored here. They live in NoteBrowse's application data
directory, keyed by vault id, so a vault copied from elsewhere cannot bring
permissions with it.

Do not write to this folder. NoteBrowse's own agent asks before touching it in
every permission mode, and `notebrowse-mcp` refuses outright.

`mcp-policy.json` can only ever _narrow_ what an MCP client was already
launched with:

```json
{
  "allowWrite": ["Projects", "Inbox"],
  "deny": ["Private"]
}
```

## Concurrency

NoteBrowse watches the folder. If you change a file:

- the search index updates within about a second;
- an open, unmodified note reloads;
- an open note with unsaved changes raises a conflict banner, and the user
  chooses.

Writes are atomic — a temporary file in the same directory, flushed, then
renamed over the target — so a reader never sees a half-written note. If you
write to a vault yourself, doing the same is a kindness.

## Ignore rules

`workspace.json` holds gitignore-style patterns. NoteBrowse also always skips
`.git/`, `node_modules/`, and dotfiles other than the ones documented here.
Ignored files are not indexed and not shown, unless the user turns that on.
