# ADR-5: `_note.css` and `_note.tailwind.css`, cascading root-first

- **Status:** Accepted
- **Date:** 2026-09-05
- **Task:** NB-031

## Context

Folders should be able to style the notes inside them. Where does the stylesheet
live, and what happens when several apply?

Options: a single `styles/` directory at the vault root with a mapping file; a
JSON configuration naming stylesheets per path; or a conventional filename in
any folder.

## Decision

A file named `_note.css` or `_note.tailwind.css` in any folder styles the notes
in that folder and every folder beneath it. Plain CSS files concatenate
root-first, so a deeper folder's rules override a shallower one's. The Tailwind
entry point is the **nearest** one, not a merge.

A note opts out entirely with `notebrowse: { styles: false }` in its front
matter.

## Why

**Discoverable.** The stylesheet is in the folder it styles. No indirection to
follow and no configuration to keep in sync with a folder that got renamed.

**Git-friendly.** Moving a folder moves its styling. Copying it copies it. A
mapping file would need updating in both cases, and would conflict on merge.

**Predictable overrides.** Root-first concatenation is how CSS already behaves,
so specificity works the way anyone writing CSS expects.

The leading underscore keeps them sorted together and marks them as not being
notes.

## Consequences

**Two Tailwind bases cannot combine.** Tailwind v4 generates a stylesheet from
an entry point and a set of candidate classes; concatenating two generated
sheets produces duplicated preflight and unpredictable ordering. So the nearest
entry wins outright, and a subfolder that wants to extend its parent imports it
explicitly.

**Plain CSS and Tailwind can coexist.** `_note.css` files concatenate and are
served whether or not Tailwind runs, so a folder can have both and a compile
failure still leaves the plain rules working.

**Invalid CSS never blocks a preview.** Diagnostics surface in the status bar
and the note renders. A stylesheet is a presentation detail; failing to compile
one should not hide someone's writing.

**These stylesheets load only into the preview document.** A hostile
`_note.css` cannot select, restyle, hide, or overlay any part of the
application, because it is never present in the application's document.
