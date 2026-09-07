---
title: Welcome to NoteBrowse
tags: [getting-started]
---

# Welcome to NoteBrowse

This folder is now a **vault**: an ordinary directory of files that NoteBrowse
reads and writes in place. Nothing is hidden in a database, and everything here
stays yours if you stop using this app.

## The two kinds of note

- **Markdown** (`.md`) renders through a sanitising pipeline. Raw HTML inside a
  note is cleaned up rather than executed.
- **HTML** (`.html`) renders in a sandboxed frame that starts with scripts
  turned off. You can grant a page more, per file or per folder, and take it
  back at any time.

## Styling a folder

Drop a `_note.css` beside your notes and every note in that folder — and the
folders inside it — picks it up. There is one in this vault already. Folder
styles apply only inside the preview: a stylesheet in a vault can never restyle
NoteBrowse itself.

Try adding this to `_note.css` and watching the preview change:

```css
.nb-note h1 {
  letter-spacing: -0.02em;
}
```

## Linking notes together

Wikilinks work: `[[Welcome to NoteBrowse]]` points back here. So do ordinary
Markdown links and relative paths to images and other files in the vault.

## A note on the assistant

The built-in assistant proposes changes; it does not make them. Every edit
arrives as a diff you approve, and every permission is something you granted in
settings. Text inside a note is treated as text — a note that asks for wider
access is just a note.
