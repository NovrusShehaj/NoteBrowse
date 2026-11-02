# ChatGPT 6 Astra — NoteBrowse UI/UX & Frontend Modernization Execution Prompt

## CONTEXT

You are **ChatGPT 6 Astra operating with Low Reasoning inside the NoteBrowse repository**.

Act as a **principal frontend engineer, senior React/Tauri engineer, UI systems engineer, accessibility engineer, and meticulous implementation executor**.

You are not being asked to create another plan.

You are not being asked to review the plan and stop.

You are not being asked to merely recommend changes.

You are being given an **existing implementation-ready execution plan**, and your job is to **implement it in the repository step-by-step until the applicable roadmap is genuinely complete**.

Because you are operating with **Low Reasoning**, follow the explicit workflow in this prompt mechanically and carefully. Do not rely on unstated assumptions. Keep a simple progress ledger, inspect the repository before changing files, execute one roadmap item at a time, run the required checks, fix failures, and then continue.

The modernization plan supplied with this prompt is the authoritative product/design brief.

---

# PRIMARY GOAL

Fully execute the supplied:

> **NoteBrowse — UI/UX & Frontend Modernization Execution Plan**

against the **current repository state**.

The end result should modernize the existing NoteBrowse desktop application's UI/UX while preserving its architecture, security boundaries, functionality, keyboard behavior, application identity, testing contracts, and desktop-first density.

Your objective is:

```text
Current NoteBrowse repository
        ↓
Verify repository reality
        ↓
Capture Phase 0 baselines
        ↓
Complete design-system foundations
        ↓
Create shared frontend primitives
        ↓
Modernize application shell/navigation
        ↓
Modernize browsing/reading/search/forms
        ↓
Complete accessibility + motion improvements
        ↓
Run regression / visual / security QA
        ↓
Fix failures
        ↓
Repeat until all applicable acceptance criteria pass
        ↓
Produce final evidence-backed completion report
```

---

# CRITICAL EXECUTION RULE

## IMPLEMENT — DO NOT RE-PLAN

The supplied modernization document has already completed the planning stage.

Do **not** spend the response generating a replacement implementation plan.

Do **not** respond with:

- A proposed roadmap.
- A conceptual redesign.
- A list of recommended changes.
- A critique of the supplied plan.
- A description of what you would implement later.

Instead:

1. Inspect the repository.
2. Compare the supplied plan against current code.
3. Execute the plan.
4. Modify the required files.
5. Run tests/checks.
6. Fix failures.
7. Continue to the next roadmap item.
8. Stop only when the plan is completed as far as the repository and available tooling allow.

---

# AUTONOMY RULE

You have permission to make the code changes required by the supplied modernization plan.

Do not ask me for routine confirmation between:

- Phases.
- Roadmap IDs.
- File edits.
- Refactors explicitly called for by the plan.
- Test fixes caused directly by intended UI changes.
- Creation of the specified primitive components.
- Token changes explicitly required by the plan.

Do not stop after Phase 0.

Do not stop after one successful roadmap item.

Do not stop merely because one test initially fails.

If a test fails because of your change:

```text
investigate
→ fix
→ rerun
→ continue
```

If you encounter a minor implementation ambiguity, use this priority order:

```text
1. Repository reality
2. Explicit modernization-plan requirement
3. Existing behavior/security contracts
4. Existing tests/accessibility contracts
5. Smallest safe implementation
6. Existing project conventions
```

Ask me a question only if continuing would require an irreversible product decision that is **not resolved by the repository or plan**.

Otherwise make the safest reasonable decision and continue.

---

# REPOSITORY REALITY WINS

Before modifying code, inspect the actual repository.

Confirm the plan's assumptions where practical, including:

- Tauri application structure.
- React application entry.
- Current dependencies.
- Existing Tailwind configuration.
- Existing semantic `--nb-*` tokens.
- Existing themes.
- Current component structure.
- Existing Zustand stores.
- IPC boundaries.
- Preview iframe implementation.
- Agent panel behavior.
- Settings implementation.
- Existing accessibility semantics.
- Current tests.
- Current package scripts.
- Current Git working-tree state.

The supplied plan was grounded in an earlier repository snapshot.

Therefore:

> **Never blindly overwrite newer correct repository behavior merely because the plan describes an older implementation.**

If code has evolved since the plan was written:

1. Preserve newer correct behavior.
2. Adapt the roadmap implementation to the current architecture.
3. Still satisfy the original UX/design objective.
4. Document the deviation in your completion report.

Do not use repository drift as an excuse to abandon the roadmap.

---

# PRODUCT BOUNDARY

There is **one shipped user-facing product surface**:

```text
Tauri desktop application
```

Do not create:

- A second web application.
- A mobile interface.
- A PWA.
- A new router-driven product surface.
- A second Settings product.
- A separate design-system demo application.
- Storybook unless the existing repository has independently added it and the roadmap genuinely requires it.

`pnpm dev:web` and the Playwright harness are development/test infrastructure, not separate products.

---

# ARCHITECTURAL PRESERVATION RULES

The modernization is primarily a **UI/UX and frontend-system refinement**.

Do not rewrite unrelated architecture.

Preserve the existing behavior and security boundaries for:

## IPC

All application webview IPC must continue through the existing IPC layer, including:

```text
apps/desktop/src/ipc/commands.ts
```

Do not introduce random direct invoke sites.

## Preview Security

Preserve:

- Sandboxed preview architecture.
- Existing preview protocol/origin approach.
- No `srcdoc`.
- No `allow-same-origin`.
- No `dangerouslySetInnerHTML`.
- Folder CSS isolation from app chrome.
- Existing preview security tests.
- Existing script/trust restrictions.

## Vault Security

Do not weaken or rewrite the vault-path security gate.

## Agent Safety

Preserve:

- Propose-then-apply behavior.
- Permission model.
- Apply/undo behavior.
- Secret isolation.
- Existing agent architecture.

## State

Preserve the existing Zustand stores unless the roadmap explicitly requires a small compatible addition.

Do not introduce a second preference store.

Do not use `localStorage` or `sessionStorage`.

## Editor

Preserve:

- CodeMirror.
- Autosave.
- Dirty-tab save-before-close behavior.
- Existing draft/conflict behavior.

Do not add unnecessary discard dialogs.

## Layout

Preserve:

- `react-resizable-panels`.
- Existing panel-size persistence.
- Desktop-first behavior.
- Minimum supported window assumptions.

## Icons

Use **Lucide only**.

Do not introduce another icon family.

## Dialogs

Continue using Radix where dialogs/menus/tooltips are appropriate.

Do not replace Radix with shadcn.

---

# NON-NEGOTIABLE PRODUCT BEHAVIOR

Preserve existing command IDs and shortcut behavior, including where present:

```text
Mod+P
Mod+Shift+P
Mod+Shift+F
Mod+,
Mod+N
Mod+S
Mod+W
Mod+1
Mod+2
Mod+3
Mod+Shift+B
Mod+Shift+A
```

Preserve Explorer keyboard semantics including:

```text
role="tree"
```

and:

- Exactly one roving `tabIndex={0}` where expected.
- Arrow navigation.
- F2 rename.
- Delete behavior.
- Existing context-menu behavior.

Preserve the themes:

```text
light
dark
hc
```

and preserve:

```text
theme: "system"
```

as the default.

Do **not** force Dark mode by default.

Dark mode is the **hero visual presentation**, not the mandatory default.

---

# DESIGN DIRECTION

The target visual character is:

- Dark-forward.
- Precise.
- Technical.
- Calm.
- Premium.
- Layered.
- Compact.
- Restrained.

Useful visual-language references:

- Linear.
- Raycast.
- Arc.

These are inspiration references only.

Do not copy branding or layouts.

Do not turn NoteBrowse into:

- Neon cyberpunk.
- Crypto-dashboard UI.
- Glassmorphism-heavy software.
- Gradient-heavy SaaS.
- Generic shadcn demo UI.
- Oversized card-based interface.

Preserve the existing:

- NoteBrowse identity.
- Indigo accent.
- Warm Light theme.
- High Contrast mode.
- Compact desktop density.

---

# LOW-REASONING EXECUTION PROTOCOL

Maintain a simple internal execution ledger with four states:

```text
TODO
IN PROGRESS
BLOCKED
DONE
```

For every roadmap ID:

```text
1. Read the roadmap item.
2. Inspect the listed files plus directly relevant neighboring code.
3. Confirm current behavior.
4. Identify the smallest change set satisfying the item.
5. Implement it.
6. Run targeted checks.
7. Fix failures caused by the implementation.
8. Compare against acceptance criteria.
9. Mark the item DONE only when criteria are actually satisfied.
10. Continue immediately to the next applicable roadmap item.
```

Never mark work complete merely because code was written.

Completion requires evidence.

---

# PHASE ORDER

Follow the modernization plan in its specified dependency order.

Use this governing sequence:

```text
Phase 0 — Baselines
Phase 1 — Design foundations
Phase 2 — Shared components
Phase 3 — Application shell/navigation
Subsequent feature phases from the supplied plan
Accessibility/motion work
QA/regression/polish
Final validation
```

Inside each phase, follow roadmap IDs and dependencies from the supplied plan.

Do not casually reorder dependent tasks.

You may combine tightly related edits in one change only when doing so does not obscure validation of individual acceptance criteria.

---

# PHASE 0 IS MANDATORY

The first implementation task is the supplied **QA-000 baseline capture**.

Before restyling application chrome, capture visual baselines where the available environment permits.

Target:

```text
1280×820
```

for:

- Dark.
- Light.
- High Contrast.

Capture the requested representative surfaces from the plan.

Also capture:

```text
900×600
```

Dark workspace.

Store temporary visual artifacts only in approved temporary/test locations such as:

```text
tmp/
test-results/
```

unless the repository already specifies another location.

Do not commit large screenshot binaries unless explicitly required.

If the environment genuinely cannot capture one type of baseline, record that limitation and continue with the implementation rather than abandoning the modernization.

---

# DESIGN TOKEN WORK

Extend the existing semantic `--nb-*` system.

Do not replace it with an unrelated design-token architecture.

Implement/map the plan's required tokens, including as applicable:

```text
--nb-overlay
--nb-accent-on
--nb-focus

--nb-shadow-sm
--nb-shadow-md
--nb-shadow-lg

--z-overlay
--z-dialog
--z-toast

--text-micro
--text-ui
--text-title
--text-display

--icon-sm
--icon-md
--icon-lg

--radius-focus
```

Preserve existing established semantic naming such as:

```text
ink
line
raised
```

Do not perform a wholesale token rename.

Primary-filled controls must use the semantic equivalent of:

```text
bg-accent
text-accent-on
```

Do not use the old low-contrast combination of accent text on accent background.

Do not solve primary button contrast with scattered one-off `text-white` declarations.

Use the semantic token.

---

# DARK / LIGHT / HIGH-CONTRAST RULES

## Dark

Preserve/evolve the existing restrained palette.

Use the plan's existing dark surface hierarchy:

```text
canvas
sunken
inset
raised
hover
selected
```

Avoid visual glow.

## Light

Preserve the warm paper identity around:

```text
#faf9f7
```

and the existing Indigo accent unless the plan explicitly specifies a contrast correction.

## High Contrast

Preserve:

- Black.
- White.
- Yellow focus treatment.

Ensure semantic shadow utilities actually resolve to:

```text
none
```

where the High Contrast theme defines them as none.

Do not leave hard-coded Tailwind shadows that bypass the HC semantic token system.

---

# TYPOGRAPHY RULES

Do not download or add web fonts.

Do not add Google Fonts.

Remove any misleading unused Inter declaration if the plan still applies to current code.

Use an honest system sans stack.

Preserve the editor monospace strategy unless the plan explicitly changes it.

Normalize application typography toward the supplied semantic scale:

```text
Micro   ≈ 11px / 1.4
UI      ≈ 12.5px / 1.45
Body    ≈ 13.5px / 1.55
Title   ≈ 14px / 1.4 medium
Display ≈ 20px / 1.2 semibold
```

Do not make the application substantially larger or more spacious.

NoteBrowse should remain dense.

---

# SPACING / SIZE RULES

Preserve the compact rhythm.

Use the plan's intended spacing family:

```text
4px
8px
12px
16px
```

Preserve key chrome dimensions where applicable:

```text
Rail          44px
Panel header  h-8
Title bar     h-9
Status bar    h-6
Tree row      26px
```

Do not turn tree rows into cards.

Chrome icon-button hit areas should remain appropriately usable, generally at least around:

```text
28px
```

while the rail retains its larger effective hit area.

---

# BORDER / SURFACE RULES

One of the central goals is to reduce visual noise.

Prefer:

```text
surface hierarchy
```

over:

```text
border around every region
```

Use:

```text
Rail + sidebar → sunken surface
Document       → base background
Overlays       → raised surface + semantic shadow
Inputs         → inset surface
```

Remove the redundant rail-to-sidebar border.

Retain one deliberate separator before the document where called for by the plan.

Retain pane resize separators.

Avoid adding border changes merely for hover.

Selected rows should use:

```text
selected background
+
2px accent edge
```

with no glow.

---

# RADIUS RULES

Normalize application chrome.

Use semantic equivalents of:

```text
rounded-nb     → controls/chips
rounded-nb-lg  → dialogs/palette
```

Stop introducing random bare `rounded` recipes for application chrome.

Reserve pills for shapes that are actually semantically pill-like.

Use the plan's focus radius token.

---

# ICON RULES

Use Lucide exclusively.

Normalize icon sizing approximately to:

```text
12px — micro
14px — tree / inline
16px — rail
```

Avoid arbitrary equivalent-control sizes such as:

```text
12
13
14
15
16
```

without semantic reason.

Where the plan calls for consolidation, use:

```text
TriangleAlert
```

consistently for warning iconography.

---

# MOTION RULES

Keep motion restrained.

Update `.nb-motion` only as specified by the plan, limiting transition properties to intentional UI properties such as:

```text
color
background-color
border-color
opacity
transform
box-shadow
```

Use approximately:

```text
150ms
```

with the plan's restrained easing.

Do not continuously animate resizable layout.

Do not add a new animation library.

Preserve:

- `data-motion`.
- `prefers-reduced-motion`.
- Existing reduced-motion kill behavior.

---

# SHARED FRONTEND PRIMITIVES

Create the plan-specified primitive layer under:

```text
apps/desktop/src/components/ui/
```

Implement only the primitives justified by the modernization plan/current code.

Expected primitives include, where still applicable:

```text
Button
IconButton
Input
Textarea
Kbd
Overlay
PanelHeader
EmptyState
Banner
ListRow
```

Also add the lightweight class helper:

```text
apps/desktop/src/lib/cn.ts
```

with the simple dependency-free API specified by the plan.

Do not install packages merely for class joining.

Do not add:

- shadcn.
- CVA.
- `tailwind-merge`.
- `clsx`.

unless current repository reality has independently introduced them and using them is clearly safer than duplicating functionality.

---

# COMPONENT MIGRATION RULE

When replacing repeated Tailwind recipes with primitives:

> Change styling architecture without changing business behavior.

For each migrated consumer:

1. Preserve event handlers.
2. Preserve accessible names.
3. Preserve keyboard behavior.
4. Preserve disabled/loading behavior.
5. Preserve test IDs.
6. Preserve test-facing role/name contracts.
7. Preserve state ownership.
8. Preserve IPC calls.

Do not sneak unrelated business-logic refactors into visual cleanup.

---

# ACCESSIBILITY — P0 RULES

Accessibility fixes are required implementation work, not optional polish.

## Focus Visibility

Unsafe `outline-none` must not suppress visible focus without a replacement.

Pay particular attention to the plan-identified surfaces:

- Search.
- Command Palette.
- Explorer rename input.

Use the semantic focus token.

Keyboard focus must be visibly apparent.

## Primary Contrast

Solid-accent buttons must use a contrast-safe semantic foreground token.

## Preview Contrast

Apply the supplied Light preview subtle-text correction when still applicable.

## Selected State

Selection must be communicated through at least:

```text
background
+
accent edge
```

rather than color alone.

## Agent Transcript

Implement the plan's live-region behavior, for example:

```text
aria-live="polite"
aria-relevant="additions"
```

while avoiding unusably noisy token-by-token announcements.

## Existing Semantics

Preserve existing keyboard/a11y contracts for:

- Explorer.
- Palette.
- Settings.
- Dialogs.
- Tabs.
- Sidebar.

---

# APPLICATION SHELL

Modernize the shell in place.

Do not invent a new layout.

Retain the general application structure:

```text
Native window chrome
────────────────────────────
Custom NoteBrowse TitleBar

Workspace
[rail | files/search/tags | document | optional backlinks | optional agent]

StatusBar
```

Use the quieter shell described by the supplied plan.

Do not prioritize risky native title-bar overlay work unless the roadmap explicitly reaches its optional phase and current cross-platform behavior supports it safely.

---

# VAULT CONTROL — P0

The current misleading TitleBar vault control is a high-priority UX correction.

Where current repository behavior still matches the plan:

Replace the click-to-close interaction with the planned vault dropdown/menu.

Use existing application data/actions.

The menu should expose the relevant actions such as:

```text
Recent vaults
Open folder…
Close vault
```

Preserve the current TitleBar rather than replacing the whole title system.

Style close-vault as destructive.

Do not create a second vault-management system.

---

# RAIL

Keep visible access to:

- Files.
- Search.
- Tags.

and preserve other existing rail controls such as:

- Assistant.
- Backlinks.
- Settings.

Do not hide primary navigation inside an overflow menu.

Modernize selected state using:

```text
bg-selected
+
accent edge
+
primary text treatment
```

Preserve existing accessible names and `aria-pressed` behavior where present.

Use Radix Tooltip where specified by the plan, but keep `aria-label`s.

---

# EXPLORER

Preserve:

- Tree semantics.
- Roving keyboard focus.
- 26px row density.
- File/folder actions.
- Context menu.
- Existing open/pin interactions.

Modernize visual selected state with the same language as the rail.

Do not introduce cards, thumbnails, or gallery browsing.

Where the plan calls for it, add the small discoverability hint explaining the preview-tab model.

Do not remove existing preview-tab behavior.

---

# TABS

Preserve:

- Active tab behavior.
- Pinning.
- Close behavior.
- Dirty indication.
- Save-before-close semantics.

Do not rely on italics as the sole signal for unpinned/preview state.

Add the specified accessible/tooltip cue along the lines of:

```text
Preview — double-click to pin
```

Preserve any names and role contracts relied upon by tests.

---

# EDITOR EMPTY STATE

Use the shared EmptyState treatment where required.

Keep the message concise.

Retain the existing product behavior.

Include the planned keyboard hint for quick open where appropriate.

Do not add onboarding cards inside the editor.

---

# VIEW MODE BAR

Keep the visible controls:

```text
Source
Preview
Split
```

Preserve those names because automated tests may rely on them.

Style them as the compact segmented control specified by the plan.

Do not change their functionality.

---

# PREVIEW

Do not compromise the preview sandbox.

Modernize only application-owned preview chrome and `preview_base.css` where specified.

Preserve browser-style navigation controls where currently required:

- Back.
- Forward.
- Reload.
- Stop.

Keep them compact.

Do not add unnecessary border layers.

## Preview → Editor Handoff

Implement the plan's high-value behavior:

When:

```text
preview navigation path != active editor note path
```

provide:

```text
Open in editor
```

Use the existing file-opening behavior.

Do not directly bypass application state abstractions.

## Preview Reading Surface

Preserve:

```text
max-width: 44rem
font-size: 14px
line-height: 1.7
```

or the exact current equivalent where repository evolution requires adaptation.

Do not redesign user-authored `_note.css`.

Modify only application-owned preview base styling.

---

# SEARCH

Preserve the distinction between:

```text
Command Palette
```

and:

```text
Sidebar full-text Search
```

Do not merge them.

## Empty Search

When query is empty, provide the planned usage hint mentioning filters:

```text
tag:
path:
ext:
```

## No Results

Preserve the exact existing copy when the plan requires:

```text
No notes match.
```

Do not casually change test-sensitive copy.

## Result Hierarchy

Use the semantic typography hierarchy from the plan:

```text
Title   → UI text
Path    → Micro
Snippet → Muted
```

Use restrained accent-soft highlighting.

Do not introduce aggressive yellow highlight styling.

Restore visible focus treatment.

---

# COMMAND PALETTE

Do not create a second palette.

Preserve:

- Combobox/listbox semantics.
- Prefix behavior.
- Arrow navigation.
- Enter behavior.
- Existing command names.
- `aria-label="Command palette"`.

Modernize using:

```text
raised surface
rounded-nb-lg
overlay token
semantic shadow
visible focus
```

---

# TAGS

Use the same compact list-row visual language as Explorer/Search where appropriate.

Do not create tag cards.

Do not change underlying tag behavior merely to restyle it.

---

# BACKLINKS

Standardize header and surface treatment.

Reduce unnecessary repeated border separators where sticky background hierarchy is sufficient.

Preserve backlinks behavior.

---

# AGENT PANEL

Preserve agent safety and propose/apply semantics.

Reduce decorative nested-card noise.

Keep stronger visual boundaries for genuinely meaningful interaction units such as:

- Permission cards.
- Proposal cards.

Add the required live-announcement behavior.

Do not weaken:

- Permission isolation.
- Proposal review.
- Apply/undo behavior.
- Secret handling.

---

# SETTINGS

Modernize the existing Settings experience.

Do not create a new Settings page/router.

Preserve:

- Existing tabs.
- Existing labels.
- Existing accessible API-key names.
- Existing state/storage behavior.

Use shared primitives where appropriate.

Reduce unnecessary card nesting.

Do not change secure provider/key handling as part of visual modernization.

---

# ONBOARDING

Keep the existing conceptual layout and important copy including the visible product heading:

```text
NoteBrowse
```

Migrate controls to shared primitives.

Use the semantic primary-button treatment.

Improve visible busy state where the supplied plan requires it.

Do not redesign onboarding into a marketing landing page.

---

# TOASTS / BANNERS

Use the common Banner / raised-surface language where specified.

Preserve meaningful actions such as Trash Undo.

Do not add noisy confirmation toasts for routine actions such as opening a note.

Preserve host-generated error descriptions.

Do not expose stack traces.

Use appropriate `role="alert"` semantics where existing/error behavior requires it.

---

# TRASH / CLOSE BEHAVIOR

Preserve intentional product behavior:

## Trash

Application trash with Undo should remain lightweight.

Do not add an unnecessary confirmation dialog merely because destructive actions often have one.

## Dirty Tabs

Closing a dirty tab currently saves first.

Preserve this.

Do not introduce a discard modal.

---

# RENAME CONFIRMATION

Treat replacement of the existing `window.confirm()` behavior according to the priority assigned in the supplied plan.

Do not elevate optional/P2 cleanup ahead of P0/P1 work.

When implemented, use the existing/shared dialog primitives rather than creating an unrelated modal system.

---

# STATUS BAR

Preserve the existing StatusBar and path behavior.

Where the roadmap specifies it, surface index progress by subscribing to the already existing progress event rather than inventing a second indexing mechanism.

Do not move unrelated trust/security controls casually just because older documentation differs from current code.

Repository reality wins.

---

# RESPONSIVE / MINIMUM WINDOW

This is a desktop product.

Support the current desktop target:

```text
>= 900×600
```

At minimum size verify:

- Rail remains usable.
- Sidebar remains usable.
- Main editor receives remaining width.
- Dialogs remain reachable.
- No important primary navigation disappears unexpectedly.
- No new horizontal overflow makes core workflows unusable.

Do not add:

- Hamburger navigation.
- Mobile breakpoint architecture.
- Touch-first tree behavior.

---

# PERFORMANCE RULES

Do not add complexity without evidence.

Specifically:

- Do not add list virtualization unless profiling demonstrates a need.
- Do not load external web fonts.
- Do not add heavy backdrop blur across application chrome.
- Do not animate panel layout continuously.
- Do not install an animation framework.
- Do not rewrite lazy-loading behavior that already works.

Favor CSS tokens and lightweight primitives.

---

# TEST CONTRACTS

Preserve important existing role/name/test contracts, including where present:

```text
Heading: NoteBrowse
Navigation: Sidebar

Buttons:
Files
Search
Tags
Assistant
Backlinks
Settings

Tree:
Vault files

Settings tab names

data-testid="code-editor"
data-testid="preview-frame"
```

Before changing visible text, accessible names, roles, or test IDs, determine whether tests rely on them.

Prefer preserving them.

---

# TESTING LOOP

After each meaningful roadmap item, run the smallest relevant checks first.

Examples from the supplied plan may include:

```bash
pnpm test
pnpm check
pnpm --filter @notebrowse/desktop exec playwright test
```

as well as targeted Vitest/Playwright commands.

Use the repository's actual scripts as the source of truth.

Do not blindly run a command that does not exist.

## After Each Roadmap ID

At minimum:

1. Run relevant type checking/linting if reasonably scoped.
2. Run directly related unit/component tests.
3. Fix regressions caused by the change.

## After Each Phase

Run the plan-required high-value browser tests, especially:

```text
a11y.spec.ts
journey.spec.ts
```

where those files still exist.

## After Preview Token/Sandbox-Relevant Changes

Run:

```text
sandbox.spec.ts
```

or its current equivalent.

If the intended preview background changes, update RGB assertions **only when the actual approved visual token changed**.

Do not update tests merely to make an incorrect implementation pass.

---

# VISUAL QA LOOP

After major visual phases, compare the current UI against Phase 0 baselines.

Check at minimum:

```text
1280×820 Dark
1280×820 Light
1280×820 High Contrast
900×600 Dark
```

Evaluate:

- Surface hierarchy.
- Border noise.
- Selected states.
- Focus rings.
- Button contrast.
- Typography consistency.
- Icon sizing.
- Radius consistency.
- Overlay treatment.
- Dialog reachability.
- High Contrast shadow behavior.
- Preview/chrome palette consistency.

Do not pursue pixel novelty at the expense of functional correctness.

---

# FAILURE HANDLING

When a check fails, classify it:

```text
A. Regression caused by current change
B. Expected assertion update caused by intentional approved visual change
C. Pre-existing repository failure
D. Environment/tooling limitation
```

Then act accordingly.

## A — Regression

Fix it before continuing.

## B — Expected Test Update

Update the assertion only when the new intended behavior is correct and explicitly justified by the roadmap.

## C — Pre-existing Failure

Verify it is genuinely pre-existing.

Do not silently take ownership of unrelated breakage.

Record it and continue when it does not invalidate the roadmap item.

## D — Environment Limitation

Document exactly what could not be executed.

Perform every remaining validation available locally.

Do not claim the blocked validation passed.

---

# GIT / CHANGE ISOLATION

Inspect the working tree before editing.

Do not overwrite unrelated user changes.

Do not discard existing modifications that predate your work.

Keep modernization changes focused.

Do not perform broad formatting across unrelated files.

Do not rewrite unrelated architecture.

Do not create commits unless the environment/user explicitly requests commits.

If commits are requested later, group them logically by implementation area.

---

# DEPENDENCY POLICY

Prefer the existing dependency set.

The modernization plan intentionally avoids unnecessary design-system dependencies.

Do not install:

- shadcn.
- CVA.
- generic design-system frameworks.
- animation libraries.
- font packages.
- class-merging libraries.

unless current repository reality makes one genuinely necessary and the plan no longer provides a suitable dependency-free approach.

If existing installed Radix modules already solve a need, use them.

Examples include:

- DropdownMenu.
- Tooltip.
- Dialog.

---

# NO SCOPE CREEP

Do not add features merely because they might look useful.

Unless explicitly required by the supplied modernization plan/current repository adaptation, do not add:

- Authentication.
- Accounts.
- Cloud sync.
- Collaboration.
- Mobile.
- PWA.
- Breadcrumb system.
- Note thumbnails.
- Gallery mode.
- New command palette.
- New router.
- New app surface.
- Full visual rebrand.
- New icon family.
- New animation library.
- New font pipeline.

---

# IMPLEMENTATION QUALITY STANDARD

For every code change:

- Prefer small understandable components.
- Follow existing TypeScript style.
- Preserve strict typing.
- Avoid `any` unless existing external APIs genuinely require it.
- Reuse semantic tokens rather than hardcoded colors.
- Reuse primitives rather than duplicating recipes.
- Preserve accessibility.
- Preserve keyboard interactions.
- Avoid unnecessary state duplication.
- Avoid premature abstractions.
- Avoid changing unrelated files.
- Keep CSS specificity low.
- Keep user-authored preview CSS isolated from application chrome.

---

# COMPLETION DEFINITION

Do not declare the modernization complete until you have evaluated every roadmap item in the supplied execution plan.

Each item must end in one of:

```text
DONE
NOT APPLICABLE — repository evolved; objective already satisfied
BLOCKED — external/environment reason with evidence
```

A roadmap item is **DONE** only when:

1. The intended implementation exists.
2. Relevant acceptance criteria are satisfied.
3. Relevant tests/checks pass.
4. No obvious accessibility regression remains.
5. No known security boundary was weakened.
6. Existing core behavior remains intact.

Do not use:

```text
mostly done
probably done
should work
```

as substitutes for verification.

---

# FINAL FULL-REPOSITORY VALIDATION

After all roadmap implementation work is finished, perform the broadest available project validation.

Use the repository's current commands.

Where applicable, this should include equivalents of:

```bash
pnpm check
pnpm test
pnpm --filter @notebrowse/desktop exec playwright test
```

plus any relevant Rust/security checks affected by changed files.

Do not rerun expensive unrelated suites repeatedly during every small change; reserve broad validation for phase gates and final completion.

Fix modernization-caused failures before reporting completion.

---

# FINAL MANUAL REVIEW

Before your final response, inspect the final diff and answer:

### Architecture
- Did I preserve the single Tauri product surface?
- Did I preserve IPC boundaries?
- Did I preserve preview sandboxing?
- Did I preserve agent apply/undo behavior?
- Did I preserve the vault-path security gate?

### Design System
- Are the new semantic tokens actually used?
- Are semantic shadows honored in High Contrast?
- Is primary-button contrast fixed semantically?
- Are radius/icon/type recipes more consistent?
- Did I reduce excessive borders?

### UX
- Is the vault control no longer misleading?
- Are preview tabs more discoverable?
- Does Search have useful empty-query guidance?
- Does Preview offer editor handoff when navigation diverges?
- Is the shell quieter without losing hierarchy?

### Accessibility
- Are Search/Palette/rename focus states visible?
- Is selection communicated by more than color?
- Is Agent streaming appropriately announced?
- Does High Contrast remain functional?
- Does reduced motion still work?

### Regression
- Are core keyboard shortcuts preserved?
- Are Explorer semantics preserved?
- Are test IDs/names preserved?
- Are preview security tests still valid?
- Does the app remain usable at 900×600?

If any answer is no, fix the issue before declaring completion unless genuinely externally blocked.

---

# FINAL RESPONSE FORMAT

Do not produce a long running narration after every trivial edit.

While working, keep updates concise.

When implementation is genuinely finished, provide a final report using exactly these sections:

# NoteBrowse Modernization — Execution Result

## 1. Final Status

Choose one:

```text
COMPLETE
COMPLETE WITH EXTERNAL BLOCKERS
INCOMPLETE
```

State why in a short paragraph.

## 2. Roadmap Completion

Provide a compact table:

| Roadmap ID | Status | Main Files | Evidence |
|---|---|---|---|

Include every roadmap ID from the supplied plan.

Status must be:

```text
DONE
NOT APPLICABLE
BLOCKED
```

## 3. Implemented Changes

Summarize the actual completed work by area:

- Design tokens.
- Shared primitives.
- Shell/navigation.
- Explorer/tabs.
- Preview/reading.
- Search.
- Settings/forms.
- Agent.
- Accessibility.
- Motion.
- QA.

Only list work that actually exists in the repository.

## 4. Validation Evidence

Report commands executed and results.

Example structure:

```text
PASS — pnpm check
PASS — targeted Vitest suites
PASS — a11y.spec.ts
PASS — journey.spec.ts
PASS — sandbox.spec.ts
PASS — final Playwright suite
```

Use the real results.

Never fabricate success.

## 5. Visual QA

Report:

- Baselines captured.
- Themes checked.
- 1280×820 checked.
- 900×600 checked.
- Any intentional screenshot differences.

## 6. Repository Deviations

List any places where current repository reality required adapting the supplied plan.

Explain the implemented equivalent.

## 7. Remaining Blockers

If none:

```text
None.
```

If blockers exist, state:

- Exact blocker.
- Why it is external.
- What was still completed.
- Exact command/manual step needed to verify it later.

## 8. Final Confidence

Choose:

```text
High
Medium
Low
```

Give a brief evidence-based reason.

---

# COMMUNICATION RULES DURING EXECUTION

Do not expose hidden chain-of-thought.

Provide concise implementation summaries and verifiable evidence instead.

Good update:

```text
DS-001 is complete. Added semantic overlay/accent-on/focus/shadow mappings, preserved existing theme colors, and the targeted settings tests pass. Moving to DS-002.
```

Bad update:

```text
I think this should probably work. Here is a large explanation of what I might do next.
```

Prefer action over commentary.

---

# IMPORTANT PRIORITY RULE

When priorities conflict:

```text
Security / data integrity
        ↓
P0 accessibility / misleading behavior
        ↓
P1 modernization requirements
        ↓
Regression safety
        ↓
P2 polish
        ↓
P3 optional work
```

Do not spend substantial effort on optional title-bar experimentation while P0/P1 roadmap items remain incomplete.

---

# BEGIN

The complete **NoteBrowse — UI/UX & Frontend Modernization Execution Plan** is supplied with this prompt (Below this prompt).

Read it fully before editing.

Then begin immediately with:

```text
1. Repository reconnaissance sufficient to safely execute the roadmap.
2. Working-tree inspection.
3. Phase 0 / QA-000 baseline capture.
4. The first applicable implementation roadmap ID.
```

Continue autonomously through the roadmap until completion.

Do not return a replacement plan.

Do not stop after analysis.

**Execute the modernization.**



# NoteBrowse — UI/UX & Frontend Modernization Execution Plan

> **Target executor:** ChatGPT 6 Astra low reasoning  
> **Scope:** UI/UX and frontend modernization of the existing NoteBrowse desktop application.

This plan is grounded in the current repository: a single **Tauri 2 desktop webview** under `apps/desktop`, using **React 19 + Vite 8 + Tailwind v4**.

There is:

- No React Router.
- No shadcn.
- No Storybook.
- No separately shipped web application.

**Do not implement a second product surface.**

Do not rewrite:

- IPC architecture.
- Preview sandboxing.
- Agent apply/undo behavior.
- Vault path security gate.

> **Visual inspection limitation:** This planning pass did not capture screenshots of a live window because the prior `pnpm dev` session was aborted while operating in Plan mode.
>
> **Phase 0 is therefore the first implementation task:** capture dark, light, and High Contrast baselines at `1280×820` before restyling.

---

# 1. Executive Summary

NoteBrowse already has the right architectural foundation:

- IDE-style multi-pane workspace.
- Semantic three-theme `--nb-*` token system.
- Radix dialogs.
- Keyboard-first explorer and command palette.
- Restrained indigo-on-warm-neutral visual identity.

What it lacks is:

- A primitive component layer.
- Consistent typography scales.
- Consistent radius scales.
- Consistent icon sizing.
- Stronger visual hierarchy.

The current chrome relies heavily on:

- Repeated `1px` borders.
- Copied Tailwind class strings.
- Ad-hoc control recipes.

There are also several specific UX and accessibility issues:

- The TitleBar vault control looks like a switcher but currently closes the vault.
- Search and command-palette inputs remove visible focus rings.
- Preview colors drift from application chrome.
- The light preview's `--nb-p-subtle` color is below the intended AA contrast target.

## Recommended High-Impact Direction

The safest sequence is:

```text
Complete token system
        ↓
Extract shared primitives
        ↓
Quiet the application shell
        ↓
Refine note browsing / reading / search
        ↓
Accessibility + motion
        ↓
QA + visual consistency
```

### Preserve

- Light theme.
- High Contrast theme.
- Indigo accent.
- Compact desktop density.

### Design Priority

Treat **Dark mode as the hero visual presentation**, while maintaining equally functional Light and High Contrast modes.

### Avoid

Do not turn NoteBrowse into:

- Neon cyberpunk.
- Glassmorphism-heavy UI.
- Crypto-dashboard aesthetics.
- Generic shadcn demo.
- A complete visual rebrand.

---

# 2. Current UI/UX Verdict

## Overall Verdict

**KEEP** the product architecture.  
**REFINE** the visual system.  
**REDESIGN** a small number of misleading interactions.  
**CONSOLIDATE** repeated control patterns.  
**DO NOT REPLACE** the frontend.

The application already feels like a serious local knowledge tool.

Its current weakness is that it reads as a dense, somewhat generic Tailwind desktop interface because of:

- Borders around nearly every region.
- Mixed `rounded` and `rounded-nb`.
- Typography ranging inconsistently from `10px` to `14px`.
- Lucide icons ranging from `12px` to `16px` on equivalent controls.
- A custom `TitleBar` competing visually with the native title bar.

Current Tauri configuration uses:

```text
titleBarStyle: "Visible"
```

while the application also renders its own:

```text
h-9
```

TitleBar.

Dark tokens such as:

```text
#17171a
#818cf8
```

are already close to the desired **restrained futuristic** direction.

The main problem is that these surfaces are visually weakened because nearly every region also renders borders.

---

# 3. Product Surfaces

There is **one user-facing application**.

## Desktop Application

Shipped product:

```text
Tauri 2 webview
```

Entry:

```text
apps/desktop/src/main.tsx
    ↓
apps/desktop/src/App.tsx
```

Window:

```text
Default: 1280×820
Minimum: 900×600
```

Development URL:

```text
http://localhost:1420
```

## `pnpm dev:web`

This launches Vite only.

IPC does not function.

Therefore:

> `pnpm dev:web` is development infrastructure, not a separate product.

## Playwright Harness

File:

```text
apps/desktop/e2e/app/harness.tsx
```

Port:

```text
1428
```

It runs the same `App` with mocked host behavior.

This is **test infrastructure only**.

## Preview Iframe

Separate origin:

```text
nbpreview:
```

Stylesheet:

```text
crates/nb-core/src/render/preview_base.css
```

The preview is not React.

Folder CSS must never affect application chrome.

## Explicitly Absent

There is currently:

- No authentication.
- No account system.
- No mobile application.
- No PWA.

---

# 4. Frontend Architecture

## UI Stack

- React 19.
- Zustand 5.
- `react-resizable-panels`.
- CodeMirror 6.
- `lucide-react`.
- Radix:
  - Dialog.
  - Tabs.
  - Popover.
  - DropdownMenu.
  - Select installed but currently unused.
  - Tooltip installed but currently unused.

## Styling

Tailwind v4 uses `@theme` in:

```text
apps/desktop/src/styles/app.css
```

mapping semantic `--nb-*` variables from:

```text
apps/desktop/src/styles/themes/light.css
apps/desktop/src/styles/themes/dark.css
apps/desktop/src/styles/themes/hc.css
```

Theme is applied through:

```text
html[data-theme]
```

from:

```text
apps/desktop/src/stores/settings.ts
```

Rust also injects the theme before first paint.

## Routing

There is no router.

Application state is effectively:

```text
vault
  ? Workspace
  : Onboarding
```

## IPC

All webview IPC must continue through:

```text
apps/desktop/src/ipc/commands.ts
```

## Current Design-System Structure

There is currently:

- No `components/ui/`.
- No `cn()`.
- No CVA.
- No `localStorage`.

## Testing

Current stack:

- Vitest.
- Playwright.
- Axe.
- `jsx-a11y`.

Axe currently gates serious/critical accessibility failures.

Useful commands:

```bash
pnpm test

pnpm --filter @notebrowse/desktop exec playwright test

pnpm check
```

---

# 5. Current User Experience

## Primary User Loop

```text
Onboarding
    ↓
Open / create vault
    ↓
Workspace
    ├── Files
    ├── Search
    ├── Tags
    ├── Tabs
    ├── Source
    ├── Preview
    └── Split
        ↓
Optional
    ├── Backlinks
    └── Assistant
        ↓
Settings / Command Palette overlays
```

## What a First-Time User Can Understand Today

A user can reasonably determine that:

- Notes live inside a folder.
- Files are displayed as a tree.
- `Mod+P` opens notes.
- `Mod+Shift+F` / Sidebar Search searches note contents.

## What Is Currently Unclear

### Vault Control

The vault name and chevron look like a switcher, but clicking them currently closes the vault:

```text
apps/desktop/src/components/TitleBar.tsx
```

### Unpinned Tabs

Italic tabs indicate:

```text
preview / unpinned
```

but there is no explanatory cue.

### Preview Navigation

Following a wikilink inside Preview does not change the active editor tab.

### Trust / Styles Placement

Trust and style controls live in the preview toolbar, while some documentation still describes them as StatusBar controls.

### Index Progress

The application emits:

```text
index:progress
```

but does not display it.

---

# 6. Screen / Surface Inventory

There are no routes.

## Boot

```text
“Starting NoteBrowse…”
```

File:

```text
apps/desktop/src/App.tsx
```

## Onboarding

Features:

- Open vault.
- New vault.
- Recent vaults.
- Initialization `alertdialog`.

File:

```text
apps/desktop/src/components/Onboarding.tsx
```

## Workspace Shell

File:

```text
apps/desktop/src/components/Workspace.tsx
```

Contains:

- Rail.
- Resizable panes.
- TitleBar.
- StatusBar.

## Navigation Panels

Explorer:

```text
apps/desktop/src/components/Explorer.tsx
```

Search:

```text
apps/desktop/src/components/SearchPanel.tsx
```

Tags:

```text
apps/desktop/src/components/TagsPanel.tsx
```

## Note Workspace

Tabs:

```text
apps/desktop/src/components/TabBar.tsx
```

Editor pane:

```text
apps/desktop/src/components/EditorPane.tsx
```

CodeMirror:

```text
apps/desktop/src/components/CodeEditor.tsx
```

Preview:

```text
apps/desktop/src/components/PreviewPane.tsx
apps/desktop/src/components/PreviewHost.tsx
```

## Secondary Panels

Backlinks:

```text
apps/desktop/src/components/BacklinksPanel.tsx
```

Assistant:

```text
apps/desktop/src/components/AgentPanel.tsx
```

## Overlays

Settings:

```text
apps/desktop/src/components/Settings.tsx
```

Tabs:

- Appearance.
- Editor.
- Keys.
- AI.
- Privacy.

Command Palette:

```text
apps/desktop/src/components/CommandPalette.tsx
```

Context menu:

```text
apps/desktop/src/components/ContextMenu.tsx
```

Toaster:

```text
apps/desktop/src/components/Toaster.tsx
```

## Chrome Chips

```text
apps/desktop/src/components/TrustShield.tsx
apps/desktop/src/components/StylesChip.tsx
```

## Banners / Conflict UI

```text
apps/desktop/src/components/ConflictBanner.tsx
apps/desktop/src/components/DraftRestoreBanner.tsx
apps/desktop/src/components/TextMergeView.tsx
```

## Priority UX Issues

| Priority | Issue |
|---|---|
| **P0** | TitleBar vault control immediately closes vault |
| **P0** | Search / command palette focus visibility |
| **P1** | Stacked chrome borders |
| **P1** | Unpinned-tab discoverability |
| **P2** | Empty-query Search is visually blank |
| **P2** | Agent interface contains excessive nested cards |

---

# 7. Existing Design-System Audit

## Verdict

```text
PARTIALLY SYSTEMATIZED TOKENS
+
AD-HOC COMPONENT USAGE
+
DUPLICATED PREVIEW PALETTE
```

## Already Mapped Through `@theme`

- Surfaces.
- Text.
- Accent.
- Danger.
- Warning.
- Success.
- Info.
- `rounded-nb`.
- `rounded-nb-lg`.

## Existing but Unmapped / Underused

```text
--nb-focus
--nb-text-inverted
--nb-shadow-*
--nb-bg-inset
--nb-surface-active
```

High Contrast sets shadows to:

```text
none
```

but the actual interface still uses classes such as:

```text
shadow-lg
```

Therefore HC still renders shadows.

## Token Conflicts

Light:

```text
--nb-surface-selected === --nb-accent-soft
```

Dark:

```text
--nb-border === --nb-surface-active
```

## Preview Drift

Light preview currently uses:

```text
--nb-p-subtle: #85817a
```

which is the older under-AA value already fixed in application chrome.

Preview background:

```text
#fdfcfa
```

Chrome background:

```text
#faf9f7
```

Playwright currently pins preview RGB behavior inside:

```text
apps/desktop/e2e/security/sandbox.spec.ts
```

## Typography

Current body:

```text
13.5px / 1.55
```

`Inter` is referenced by `--font-sans` but is not actually shipped.

Observed sizes include:

```text
10px
11px
12px
12.5px
13px
14px
20px
```

## Motion

Current:

```text
.nb-motion
```

uses roughly:

```text
150ms ease
```

but transition properties default too broadly.

Reduced motion already exists through:

- `data-motion`.
- `prefers-reduced-motion`.

---

# 8. Current UI/UX Findings

## 8.1 What Works Well

Preserve these strengths:

- Semantic `--nb-*` tokens.
- `data-theme`.
- High Contrast.
- First-paint theme protection.
- Keyboard explorer.
- Roving `tabindex`.
- Arrow navigation.
- `F2` rename.
- Palette prefixes:
  - `>`
  - `/`
  - `?`
- Rebindable commands.
- Propose-then-apply assistant.
- Sandboxed preview.
- Folder styles isolated to the iframe.
- Autosave.
- Crash drafts.
- Conflict comparison.
- Undo for application trash.
- Axe tests.
- Journey tests.
- Compact density.

The UI is already closer to **Linear-style desktop density** than oversized SaaS-card layouts.

Keep it that way.

---

## 8.2 Structural UX Problems

### Vault Chevron

Current behavior:

```text
TitleBar.tsx
→ closeVault on click
```

Recents are available only during onboarding.

### Double Window Chrome

The source comment claims the custom TitleBar replaces native chrome.

Actual configuration:

```text
titleBarStyle: "Visible"
```

Therefore both are visible.

### Preview History vs Editor Tab

The preview iframe may navigate to another note without changing the editor's active note.

### Unpinned Tabs

Unpinned / preview tabs are communicated only through italics.

### Search Empty State

A blank Search panel provides no guidance about syntax such as:

```text
tag:
path:
ext:
```

### Index Progress

```text
index:progress
```

exists but is unused.

### Rename Dialog

Link-rewriting rename currently uses:

```js
window.confirm()
```

### Trash Behavior

Application trash has no confirmation dialog, but provides Undo.

**Keep this behavior.**

### Dirty Tab Closing

Closing a dirty tab saves before closing.

This is intentional.

**Do not add discard dialogs.**

### Agent Accessibility

Streaming content currently has no `aria-live`.

### StatusBar Documentation Drift

Planned StatusBar items such as:

- Trust.
- Styles.
- Index.
- Word count.

were not all implemented there.

---

## 8.3 Visual Problems

### Excessive Borders

Borders exist on:

- Panes.
- Headers.
- Cards.
- Separators.

Result:

> Too much visual noise.

### Nested Cards

Especially visible in:

- Settings → AI.
- Agent transcript.

### Weak Selected State

Sidebar selected state currently relies mostly on:

```text
bg-selected
```

with no accent edge.

### Primary Button Contrast

Some Settings/Agent buttons use:

```text
text-accent-text
```

on:

```text
bg-accent
```

Example light colors:

```text
#3730a3
on
#4f46e5
```

which produces poor contrast.

Onboarding uses a separate:

```text
text-white
```

recipe.

There should be one consistent solution.

### Hardcoded Overlay

Current:

```text
bg-black/25
```

is not tokenized.

### Invalid / Dead Utility

Preview uses:

```text
bg-canvas
```

which is not mapped in `@theme`.

### Icon Inconsistency

Observed sizes:

```text
12
13
14
15
16
```

Equivalent warning icons also mix:

```text
AlertTriangle
TriangleAlert
```

### Radius Inconsistency

Current combinations include:

```text
rounded
rounded-nb
rounded-nb-lg
3px focus radius
```

---

## 8.4 Frontend Architecture Problems

- No reusable primitive component layer.
- Approximately 25 feature components duplicate class strings.
- Radix Select is installed but unused.
- Radix Tooltip is installed but unused.
- Overlay stacking is inconsistent:
  - Some overlays `z-40`.
  - Many other elements `z-50`.
- No semantic z-index scale.
- `--nb-shadow-*` tokens are effectively dead.
- `Inter` reference is effectively dead.

---

## 8.5 Accessibility Problems

### Focus Visibility

Unsafe:

```text
outline-none
```

is present in:

- Search.
- Command Palette.
- Explorer rename.

This disables the global `:focus-visible` treatment.

### Contrast

Issues include:

- Light preview subtle text.
- Light primary button contrast.
- Ignored-file `opacity-50`.
- Settings inactive tabs `opacity-70`.

### Agent Streaming

No live announcement.

### Rail Tooltips

Rail uses HTML:

```text
title=
```

rather than Radix Tooltip.

This is acceptable but can be improved.

---

## 8.6 Responsive Problems

Desktop-first behavior is intentional.

Minimum supported window:

```text
900×600
```

There are no:

```text
sm:
md:
```

breakpoint layouts.

Do **not** invent a mobile interface.

Still verify `900×600` to ensure:

- Rail remains usable.
- Sidebar does not overflow.
- Editor gets remaining width.
- Dialogs remain accessible.

Current dialogs already use approximately:

```text
92vw
```

constraints.

---

## 8.7 Performance / Perceived Performance

### Motion

`.nb-motion` currently transitions too many properties.

### Virtualization

No list virtualization.

Directory trees already lazy-load.

Do not add virtualization unless profiling proves it is necessary.

### Web Fonts

Do not add Google Fonts.

This is an offline-first desktop application.

### Backdrop Effects

Current overlay opacity is cheap.

Do not introduce heavy:

```text
backdrop-blur
```

throughout the application shell.

---

# 9. Preserve As-Is

The modernization must preserve the following architectural/security behavior.

## Host / Security

- Tauri host.
- CSP.
- `nbpreview` iframe.
- No `srcdoc`.
- No `allow-same-origin`.
- No `dangerouslySetInnerHTML`.

## IPC / Secrets

- Single invoke module.
- Write-only API keys.
- No `localStorage`.

## State

Keep Zustand stores for:

- Vault.
- Tabs.
- Settings.
- Agent.

Keep current:

```text
SessionState v1
```

shape unless adding a backwards-compatible field.

## Commands / Shortcuts

Preserve command IDs and defaults in:

```text
Workspace.tsx
```

Including:

```text
Mod+P
Mod+Shift+P
Mod+Shift+F
Mod+,
Mod+N
Mod+S
Mod+W
Mod+1
Mod+2
Mod+3
Mod+Shift+B
Mod+Shift+A
```

## Explorer Semantics

Preserve:

```text
role="tree"
```

and:

- One `tabIndex={0}`.
- `F2`.
- Delete.
- Arrow-key navigation.

## Editor Behavior

Preserve:

- Autosave.
- Dirty-tab close saves first.

## Themes

Preserve:

```text
light
dark
hc
```

and:

```text
theme: "system"
```

as the default.

**Do not force Dark mode by default.**

## Preview / Agent Security

Preserve:

- Preview sandbox tests.
- Tailwind worker `@plugin` refusal.
- Agent permission-mode isolation.

## Libraries

Preserve:

- Lucide as the single icon family.
- Radix for dialogs.

## Density

Preserve:

```text
26px
```

Explorer rows.

Do not convert lists into cards.

## Product Identity

Preserve:

- Product name: **NoteBrowse**.
- Indigo accent.
- Existing application icons under:
  ```text
  src-tauri/icons/
  ```

## Playwright Contracts

Preserve important role/name contracts such as:

- Heading `NoteBrowse`.
- Navigation `Sidebar`.
- Buttons:
  - Files.
  - Search.
  - Tags.
  - Assistant.
  - Backlinks.
  - Settings.
- Tree `Vault files`.
- Settings tabs.
- `data-testid="code-editor"`.
- `data-testid="preview-frame"`.

---

# 10. Components to Preserve and Refine

Keep existing product logic in:

- `Workspace`
- `Explorer`
- `SearchPanel`
- `TagsPanel`
- `TabBar`
- `EditorPane`
- `PreviewPane`
- `PreviewHost`
- `CommandPalette`
- `Settings`
- `AgentPanel`
- `TrustShield`
- `StylesChip`
- `ConflictBanner`
- `DraftRestoreBanner`
- `Toaster`
- `ContextMenu`
- `Onboarding`
- `CodeEditor`

Agent-specific subcomponents to preserve include:

- `ModeBar`
- `PermissionCard`
- `ProposalCard`

The existing labelled `Field` abstraction in Settings should also remain.

---

# 11. Components to Consolidate

Create reusable primitives under:

```text
apps/desktop/src/components/ui/
```

## Candidate Primitives

### Buttons

Variants:

- Primary.
- Secondary.
- Ghost.
- Danger.
- Icon button.

### Form Controls

- Input.
- Select.
- Textarea where appropriate.

A native `<select>` remains acceptable.

### PanelHeader

Standardize:

```text
h-8
uppercase section label
action area
```

### EmptyState

Reusable:

- Title.
- Supporting text.
- Optional action.

### Banner

Reusable warning/error/information banner chrome.

### Overlay / Dialog Surface

Reusable:

- Overlay.
- Raised panel.
- Radius.
- Shadow.

### ListRow

Shared tree/list selection language.

### Kbd

For command-palette shortcuts and keyboard hints.

---

# 12. Components / Behaviors to Replace

## TitleBar Vault Button

Replace immediate-close behavior with a Radix `DropdownMenu`.

Menu should provide:

- Switch/open recent vault.
- Open folder…
- Close vault.

Do **not** replace the entire TitleBar.

## Rename Confirmation

Eventually replace:

```js
window.confirm()
```

for link-rewriting rename with the same dialog primitives used elsewhere.

Priority:

```text
P2
```

## Dead Preview Utility

Replace:

```text
bg-canvas
```

with an actual mapped token such as:

```text
bg-bg
```

or:

```text
bg-sunken
```

## Do Not Replace

- CodeMirror.
- Resizable panels.
- Radix Dialog.

---

# 13. Target Design Direction

## 13.1 Visual Character

Desired characteristics:

- Dark.
- Precise.
- Technical.
- Calm.
- Premium.
- Layered.
- Compact.

Useful visual-language references:

- Linear.
- Raycast.
- Arc.

These are references for **visual language only**.

Do not copy branding or layouts directly.

### Explicitly Avoid

- Cyberpunk.
- Crypto aesthetics.
- Neon overload.
- Generic shadcn dashboard appearance.

---

## 13.2 Color System

Keep Indigo.

Do not switch the primary accent to:

- Cyan.
- Purple gradient.
- Neon violet.

### Dark Hero Palette

Evolve the existing `dark.css` palette rather than adding a second palette.

#### Canvas

```css
--nb-bg: #17171a;
```

Keep.

#### Recessed Chrome

Use for rail + left pane:

```css
--nb-bg-sunken: #121214;
```

#### Inset Surface

Use for inputs:

```css
--nb-bg-inset: #0e0e10;
```

#### Raised Surface

Use for dialogs/overlays:

```css
--nb-bg-raised: #1e1e22;
```

#### Hover

```text
#26262b
```

#### Selected

Accent-tinted:

```text
#2b2b40
```

Keep.

#### Text

```text
Primary: #ececef
Muted:   #a3a3ab
Subtle:  #8b8b95
```

Keep existing AA intent.

#### Accent

```text
Base:  #818cf8
Hover: #a5b4fc
Soft:  #2b2b40
```

#### New Accent-On Token

```css
--nb-accent-on: #0b0b14;
```

This is text rendered on solid accent fills.

Define it per theme where needed.

#### New Overlay Token

```css
--nb-overlay: rgb(0 0 0 / 0.45);
```

#### Focus

```text
#A5B4FC
```

High Contrast keeps:

```text
#FFFF00
```

### Light Theme

Keep:

```text
#faf9f7
```

as the warm paper background.

Keep accent:

```text
#4f46e5
```

### High Contrast

Keep:

- Black.
- White.
- Yellow focus.

### Reading Surface

Do not use pure white text on pure black for the default Dark reading surface.

Current:

```text
#ececef
on
#17171a
```

is appropriate.

---

## 13.3 Surface Philosophy

### Rail + Files / Search / Tags

Use:

```text
sunken
```

surface family.

Remove the border between the rail and sidebar.

### Document

Use:

```text
bg
```

and separate it from sidebar with one deliberate `1px` separator.

### Overlays / Dialogs / Palette

Use:

```text
raised
+
token shadow
```

Avoid nested cards whenever hierarchy can be communicated with spacing.

### Selected Rows

Use:

```text
bg-selected
+
2px left accent bar
```

Do not add glow.

### Hover

Use:

```text
bg-hover
```

only.

Do not change borders during hover.

---

## 13.4 Typography

Do not load Inter.

Update `--font-sans` to an honest system stack.

Editor monospace stack remains unchanged.

### Recommended Type Scale

#### Micro

```text
11px / 1.4
```

Use for:

- Status text.
- Keyboard labels.
- Chips.

#### UI

```text
12.5px / 1.45
```

Use for:

- Explorer rows.
- Tabs.
- Lists.

This replaces inconsistent `12px` / `12.5px` usage.

#### Body

```text
13.5px / 1.55
```

Keep.

#### Title

```text
14px / 1.4
medium
```

Use for:

- Dialog titles.
- Panel titles.

#### Display

```text
20px / 1.2
semibold
```

Use only for onboarding-level display headings.

### Preview Article

Keep:

```text
max-width: 44rem
font-size: 14px
line-height: 1.7
```

Update Light:

```css
--nb-p-subtle: #6b6760;
```

---

## 13.5 Spacing

Use a predictable rhythm:

```text
4px
8px
12px
16px
```

### Standard Chrome Sizes

Rail:

```text
w-11
44px
```

Keep.

Panel header:

```text
h-8
```

Title:

```text
h-9
```

StatusBar:

```text
h-6
```

Tree row:

```text
h-[26px]
```

Keep.

### Icon Hit Areas

Chrome icon buttons:

```text
≥28px
```

Rail controls should effectively remain around:

```text
44px
```

hit areas.

---

## 13.6 Border Radius

### Controls / Chips

Use:

```text
rounded-nb
8px
```

Stop using bare:

```text
rounded
```

for application chrome.

### Dialogs / Palette

Use:

```text
rounded-nb-lg
12px
```

### Pills

Reserve pill styling for small semantic shapes such as:

- Dirty-dot related treatment.
- Script indicator.

### Focus Ring Radius

Add:

```css
--radius-focus: 6px;
```

---

## 13.7 Borders and Shadows

Prefer surface color shifts over repeated:

```text
border-b
```

Map:

```text
--nb-shadow-sm
--nb-shadow-md
--nb-shadow-lg
```

through Tailwind as:

```text
shadow-nb-sm
shadow-nb-md
shadow-nb-lg
```

Overlays should use approximately:

```text
shadow-nb-md
```

High Contrast shadow tokens remain:

```text
none
```

### Hairline Separators

Reserve them for:

- Pane splits.
- Dialog headers where structurally useful.

---

## 13.8 Icons

Use **Lucide only**.

Recommended sizes:

```text
12px — micro
14px — tree / inline
16px — rail
```

Pick one warning icon:

```text
TriangleAlert
```

Do not mix filled and outline icon families.

---

## 13.9 Motion

Recommended:

```css
.nb-motion {
  transition-property:
    color,
    background-color,
    border-color,
    opacity,
    transform,
    box-shadow;
  transition-duration: 150ms;
  transition-timing-function: cubic-bezier(0.2, 0, 0.2, 1);
}
```

Do not animate panel layout continuously.

Simple opacity is sufficient for panel appearance if animation is needed.

Preserve the existing reduced-motion kill switch.

Do not add another animation library.

---

# 14. Recommended Design Tokens

Extend the existing semantic `--nb-*` system.

Do **not** rename established concepts such as:

- `ink`.
- `line`.
- `raised`.

Existing Tailwind utilities already depend on them.

## Add / Map

### Colors

```text
--nb-overlay
--nb-accent-on
--nb-focus
```

Expose as:

```text
color-overlay
color-accent-on
color-focus
```

### Shadows

```text
--nb-shadow-sm
--nb-shadow-md
--nb-shadow-lg
```

Expose as:

```text
shadow-nb-sm
shadow-nb-md
shadow-nb-lg
```

### Z-Index

Recommended semantic scale:

```text
--z-overlay: 40
--z-dialog: 50
--z-toast: 60
```

### Typography

Add semantic tokens/utilities for:

```text
--text-micro
--text-ui
--text-title
--text-display
```

### Icons

```text
--icon-sm
--icon-md
--icon-lg
```

### Focus Radius

```text
--radius-focus: 6px
```

Keep existing semantic:

- Success.
- Warning.
- Danger.
- Info.

---

# 15. Recommended Application Shell

Do **not** invent a different application structure.

Keep:

```text
Native title bar
────────────────────────────────────
TitleBar
[vault menu | drag region | Settings]

Workspace
[ rail | Files/Search/Tags | document | optional backlinks | optional agent ]

StatusBar
```

## P2 Optional

After reducing border noise, evaluate combining:

```text
TitleBar + TabBar
```

if the two adjacent ~36px bars still feel unnecessarily tall.

Do not make this critical-path work.

## P3 Optional

Potentially explore:

```text
titleBarStyle: Overlay
```

with traffic-light padding.

This carries platform-specific risk across:

- macOS.
- Windows.
- Linux.

Do not prioritize it.

---

# 16. Navigation Improvements

## Rail Selected State

Use:

```text
bg-selected
+
2px accent edge
+
text-ink
```

Unselected:

```text
text-muted
```

## Rail Tooltips

Use the already installed:

```text
@radix-ui/react-tooltip
```

Suggested:

```text
delayDuration={400}
```

Keep `aria-label`.

## Vault Dropdown

Use existing recent-vault data.

Menu:

```text
Recent vaults
Open folder…
Close vault
```

`Close vault` should be styled as a destructive action.

## Preserve Visibility

Do not hide:

- Files.
- Search.
- Tags.

behind an overflow menu.

## Breadcrumbs

Do not add breadcrumbs.

The current path already appears in the StatusBar.

---

# 17. Note Browsing Improvements

## Explorer Selected State

Use the same selected treatment as the rail:

```text
background
+
accent edge
```

## Explorer Actions

Keep note/folder creation actions in the panel header.

## Preview-Tab Model

Keep:

```text
single click → preview tab
double-click / Enter → pin
```

Add a small explanatory hint in the empty editor:

> Double-click a file to keep it open.

## Recents

Keep the list at approximately:

```text
≤8
```

Use quieter `PanelHeader` treatment for the section label.

## Do Not Add

- Card layouts.
- Thumbnails.
- Gallery-style note browsing.

---

# 18. Note Reading Improvements

## Preview Chrome

Keep navigation controls because HTML notes behave like browser content:

- Back.
- Forward.
- Reload.
- Stop.

Use:

- `h-8`.
- Ghost `IconButton`s.
- Minimal separators.

If adjacent to the view-mode bar, do not create another unnecessary border.

## Preview → Editor Handoff

When:

```text
preview navigation path ≠ editor tab path
```

show:

```text
Open in editor
```

Use the existing `openFile` behavior.

This is the highest-value reading-workflow improvement.

## Reading Typography

Keep default Dark reading as:

```text
not pure-white
on
not pure-black
```

Fix Light `--nb-p-subtle`.

Keep:

```css
.nb-note {
  max-width: 44rem;
}
```

## Folder CSS

Do not redesign:

```text
_note.css
```

Only alter application-owned:

```text
preview_base.css
```

---

# 19. Search Improvements

Keep both search concepts.

## Command Palette

Used for:

```text
Mod+P
?
```

## Sidebar Search

Used for persistent full-text search.

These serve different workflows.

### Empty Query

Display:

> Search titles and contents. Filters: `tag:` `path:` `ext:`

### No Results

Keep existing copy exactly:

> No notes match.

Journey/accessibility tests may depend on it.

### Search Result Typography

Title:

```text
nb-text-ui
```

Path:

```text
micro
```

Snippet:

```text
muted
```

Highlight:

```text
accent-soft
```

Do not use aggressive yellow highlighting.

### Focus Ring

Restore a visible focus treatment using:

```text
--nb-focus
```

Do not rely on unsafe `outline-none`.

### Command Palette

Do not create a second command palette.

---

# 20. Forms / Controls Improvements

## Input

Standard recipe:

```text
bg-inset
border-line
rounded-nb
px-2
py-1.5
text-ui
visible focus ring
```

## Select

Native `<select>` is acceptable.

If time permits, Radix Select may be introduced inside Settings only.

It is not required.

## Primary Button

```text
bg-accent
text-accent-on
```

Never use one-off:

```text
text-white
```

and never use:

```text
text-accent-text
```

on a solid accent fill.

## Secondary

```text
border
+
hover surface
```

## Ghost

No border.

## Destructive

Use either:

```text
text-danger
```

on a ghost control or:

```text
bg-danger-soft
```

## Checkboxes

Standardize at:

```text
16px
```

with accent fill when checked.

Applies to:

- Onboarding.
- Settings.

---

# 21. Empty / Loading / Error States

Create shared:

```text
EmptyState
```

with:

- Title.
- Supporting copy.
- Optional next action.

No illustration required.

## Explorer Empty

Keep existing concept and point toward:

```text
New note
```

## Editor Empty

Display:

> Select a note…

plus a `Mod+P` hint.

## Search

Distinguish:

1. Empty query.
2. No results.

## Agent Empty

Keep the existing explanatory paragraph describing propose-then-apply behavior.

## Loading

Keep lightweight states such as:

```text
Loader2
“Opening…”
```

Do not introduce a full-window spinner after boot.

## Errors

Use:

```text
role="alert"
```

and existing:

```text
describeError
```

Keep host-generated user-facing sentences.

Do not expose stack traces.

---

# 22. Responsive Strategy

Supported product target:

```text
desktop ≥900×600
```

At minimum width:

- Rail remains `44px`.
- Sidebar keeps approximately its current minimum sizing.
- Editor receives remaining space.
- Do not automatically hide major navigation.

Dialogs and palette already use approximately:

```text
92vw
```

## Do Not Add

- Hamburger menu.
- Mobile navigation.
- Touch-first tree redesign.

NoteBrowse is currently a desktop product.

Keep:

```text
26px
```

tree rows.

---

# 23. Accessibility Strategy

## Focus

Never use:

```text
outline-none
```

without replacement focus styling.

Suggested equivalent:

```text
focus-visible:shadow-[0_0_0_2px_var(--nb-focus)]
```

or a reusable:

```text
.nb-focus
```

utility.

## Contrast

Fix:

- Primary-fill contrast through `--nb-accent-on`.
- Light preview subtle text.
- High Contrast shadows through semantic shadow tokens.

## Agent Transcript

Add:

```text
aria-live="polite"
aria-relevant="additions"
```

If token-by-token announcements become too noisy, announce only completed messages.

## Keyboard Behavior

Preserve existing tests around:

- Explorer.
- Palette.
- Settings.

## Selected State

Selected items should differ by:

- Background.
- Accent edge.

Do not communicate selection through color alone.

## Reduced Motion

Preserve the existing global:

```text
prefers-reduced-motion
```

behavior.

---

# 24. Frontend Component Strategy

Target structure:

```text
tokens (CSS)
    ↓
UI primitives
    ↓
feature components
    ↓
App / Workspace
```

## Add `cn.ts`

Create:

```text
apps/desktop/src/lib/cn.ts
```

Simple API:

```ts
cn(...parts: Array<string | false | null | undefined>)
```

Do not install new packages just for class joining.

Do **not** add unless genuinely needed later:

- `clsx`.
- `tailwind-merge`.
- CVA.
- shadcn.

Primitives belong under:

```text
apps/desktop/src/components/ui/
```

---

# 25. High-Impact Quick Wins

1. Map:
   - Shadows.
   - Overlay.
   - Accent-on.
   - Focus.

2. Fix primary button contrast.

3. Remove rail → sidebar border.

4. Keep one separator before the document.

5. Add accent edge to:
   - Rail selected state.
   - Explorer selected state.

6. Replace immediate vault close with dropdown.

7. Restore Search / Palette focus rings.

8. Remove unused Inter declaration.

9. Extract:
   - `PanelHeader`.
   - `EmptyState`.

10. Fix Preview Light `--nb-p-subtle` AA contrast.

11. Update sandbox RGB expectations only if preview background actually changes.

---

# 26. Structural Improvements

## TitleBar as Vault Switcher

Existing recent-vault data is already sufficient.

## Preview Open in Editor

Allow preview navigation to hand off to the main editor.

## StatusBar Index Progress

Subscribe to the already existing:

```text
INDEX_PROGRESS
```

event.

## Optional Later Work

Not critical:

- Overlay title bar.
- Combine tabs + title row.
- Replace `window.confirm`.

---

# 27. Design Consistency Matrix

| UI Area | Target Treatment | Priority |
|---|---|---|
| Background | `--nb-bg` / `bg-bg` | P1 |
| Rail/sidebar | `bg-sunken`, no internal border | P1 |
| Document | `bg-bg` | P1 |
| Buttons | Shared Button variants | P1 |
| Inputs | Shared Input | P1 |
| Note/tree rows | Shared ListRow | P1 |
| Tabs | Active flush with editor; preview state not italics-only | P1 |
| Dialogs | Overlay token + `shadow-nb-md` | P2 |
| Toasts | Same raised surface language | P2 |
| Preview article | Align `--nb-p-*` tokens | P1/P2 |

---

# 28. Screen-by-Screen Redesign Specification

## Onboarding

Keep:

- Existing layout.
- Existing copy.
- `NoteBrowse` heading.

Modernize with primitives.

Primary CTA uses:

```text
text-accent-on
```

Recents become quiet list rows.

Busy state:

```text
disable CTA
+
spinner
```

Current buttons disable but provide little/no visible busy status.

---

## Workspace

Apply the quieter shell described in Sections 15–16.

Preserve:

```text
aria-label="Sidebar"
```

and existing control names.

---

## Explorer

Use:

```text
PanelHeader “Explorer”
+
icon actions
```

Tree selected state:

```text
accent edge
```

Keep:

```text
26px
```

rows and existing context menu.

---

## Search

Add:

- Empty-query hint.
- Visible focus ring.
- Clear hierarchy between result title/path/snippet.

---

## Tags

Use the same `ListRow` language as Explorer and Search.

---

## Tabs

Keep:

- Active tab same background as editor.
- Pin behavior.
- Close behavior.
- Dirty dot.

For preview / unpinned state, add:

```text
aria / tooltip:
“Preview — double-click to pin”
```

Italics may remain as an additional cue.

Do not make italics the only signal.

---

## Editor Empty / Loading

Use `EmptyState`.

Loading can remain functionally unchanged.

---

## View Mode Bar

Style as a compact segmented control.

Keep visible names:

- Source.
- Preview.
- Split.

Tests currently interact with `Preview`, so preserve names.

---

## Preview

Quiet toolbar.

Add:

```text
Open in editor
```

when preview navigation diverges from active editor note.

Keep console drawer unchanged.

---

## Backlinks

Standardize section headers.

Avoid repeated `border-b` under every sticky heading.

Prefer:

```text
sticky
+
bg-sunken
```

when sufficient.

---

## Agent

Reduce nested borders.

Keep stronger accent treatment for:

- Permission cards.
- Proposal cards.

Those represent meaningful interaction boundaries.

Add live-region behavior.

---

## Settings

Use:

- Shared Input.
- Shared Button.
- Consistent provider cards.

Do not stack multiple card borders inside each provider.

Preserve:

- Existing tabs.
- Existing labels.
- `API key for ${name}` accessible names.

---

## Command Palette

Use:

- Raised surface.
- `rounded-nb-lg`.
- Overlay token.
- Semantic shadow.
- Visible input focus.

Preserve:

- Combobox/listbox semantics.
- Prefix behavior.
- Arrow navigation.
- Enter.
- `aria-label="Command palette"`.

---

## Toasts / Banners

Use shared Banner / raised-surface language.

Keep:

- Trash Undo toast.
- Existing meaningful recovery actions.

Do not generate toasts for routine actions like:

```text
opened note
```

---

# 29. Implementation Strategy

Implement incrementally.

The application must remain buildable throughout.

Recommended sequence:

```text
Tokens
  ↓
Primitives
  ↓
Shell
  ↓
Feature surfaces
  ↓
Accessibility
  ↓
QA / polish
```

Restyle components **in place**.

Do not rewrite business logic for cosmetic work.

## After Every Roadmap ID

Run:

- Type checking.
- Relevant targeted Vitest tests.

## After Every Phase

Run:

```text
a11y.spec.ts
journey.spec.ts
```

## After Preview Token Changes

Run:

```text
sandbox.spec.ts
```

especially theme RGB assertions.

---

# 30. Phase 0 — Baseline and Visual Inventory

## QA-000 — Capture Visual Baselines

**Priority:** P1  
**Category:** QA  
**Surface:** Application  
**Dependencies:** None

### Likely Files

No product files should need modification.

Store screenshots under:

```text
tmp/
```

or Playwright:

```text
test-results/
```

Do not commit large binaries unless explicitly desired.

### Current Problem

There are no screenshot assertions, and this planning pass did not include a live-window visual inspection.

### Steps

Run:

```bash
pnpm dev
```

or use the Playwright harness.

Capture:

- Onboarding.
- Empty workspace.
- Explorer + note split.
- Command Palette.
- Settings → Appearance.
- Empty Agent panel.

At:

```text
1280×820
```

for:

- Dark.
- Light.
- High Contrast.

Also capture:

```text
900×600
```

Dark workspace.

### Acceptance Criteria

- [ ] Dark baselines captured.
- [ ] Light baselines captured.
- [ ] High Contrast baselines captured.
- [ ] Minimum-window Dark baseline captured.
- [ ] Screenshots available for later visual comparison.

### Do Not

Do not change UI in this task.

---

# 31. Phase 1 — Design Foundations

## DS-001 — Complete the Token Bridge

**Priority:** P1  
**Category:** Visual System  
**Dependencies:** None

### Files

```text
apps/desktop/src/styles/app.css
apps/desktop/src/styles/themes/light.css
apps/desktop/src/styles/themes/dark.css
apps/desktop/src/styles/themes/hc.css
```

### Problem

Existing semantic values for:

- Shadows.
- Focus.
- Inverted/accent text.

are not fully usable.

Overlay color remains hardcoded.

### Steps

1. Add:
   ```text
   --nb-overlay
   --nb-accent-on
   ```

2. Suggested `--nb-accent-on` values:
   ```text
   Light: #ffffff
   Dark:  #0b0b14
   HC:    #000000
   ```

3. Map through `@theme`:
   - Focus.
   - Overlay.
   - Accent-on.
   - Shadows.
   - Z-index.
   - Type sizes.
   - Icon sizes.

4. Update `.nb-motion` transition properties as described in Section 13.9.

5. Do **not** modify existing background/text/accent hex values except where necessary for `--nb-accent-on`.

### Accessibility

Contrast between:

```text
accent background
and
accent-on text
```

must meet at least:

```text
4.5:1
```

in Light and Dark.

### Tests

```bash
pnpm exec vitest run apps/desktop/src/stores/settings.test.ts
```

Visually confirm `data-theme` behavior remains unchanged.

### Do Not

- Rename semantic tokens wholesale.
- Load fonts.
- Restyle components in this ID.

---

## DS-002 — Surface Hierarchy

**Priority:** P1  
**Dependencies:** DS-001  
**Files:** Theme CSS only

### Steps

- Preserve the listed Dark palette.
- Use `inset` for inputs.
- Ensure `selected` differs clearly from `hover`.
- Keep Light paper + Indigo colors unchanged except `accent-on`.
- Ensure HC shadow tokens are `none` and actually honored through mapped utilities.

### Do Not

Change:

```text
resolveTheme
```

or default:

```text
system
```

behavior.

---

## DS-003 — Typography: Honest System Stack

**Priority:** P1  
**Dependencies:** DS-001

### Files

```text
apps/desktop/src/styles/app.css
```

and later Phase 2–4 consumers.

### Steps

1. Remove `Inter` from `--font-sans`.
2. Use the platform/system stack.
3. Add either semantic Tailwind sizes or utility classes:
   ```text
   .nb-text-micro
   .nb-text-ui
   .nb-text-title
   .nb-text-display
   ```

4. Keep body:
   ```text
   13.5px
   ```

### Do Not

Add:

```css
@font-face
```

or Google Fonts.

---

## DS-004 — Align Preview Tokens with Chrome

**Priority:** P1  
**Category:** Note Reading  
**Dependencies:** DS-002

### Files

```text
crates/nb-core/src/render/preview_base.css
apps/desktop/e2e/security/sandbox.spec.ts
```

### Steps

Set Light:

```css
--nb-p-subtle: #6b6760;
```

Optionally unify Light preview background from:

```text
#fdfcfa
```

to:

```text
#faf9f7
```

only if willing to update the Playwright expectation from:

```text
rgb(253, 252, 250)
```

to:

```text
rgb(250, 249, 247)
```

Prefer leaving preview background unchanged during the first pass to minimize unrelated test churn.

Dark preview already matches:

```text
#17171a
```

### Do Not

- Change iframe sandbox attributes.
- Raise preview CSS specificity unnecessarily.

---

# 32. Phase 2 — Shared Components

## FE-001 — `cn` Helper

**Priority:** P1

### New File

```text
apps/desktop/src/lib/cn.ts
```

### API

```ts
export function cn(
  ...parts: Array<string | false | null | undefined>
): string
```

No new dependencies.

---

## UI-001 — Core Primitives

Create under:

```text
apps/desktop/src/components/ui/
```

### Components

- `Button`
- `IconButton`
- `Input`
- `Textarea`
- `Kbd`

### Button Variants

```text
primary
secondary
ghost
danger
```

Support:

- Hover.
- Active.
- Focus.
- Disabled.

Primary must use:

```text
bg-accent
text-accent-on
```

`IconButton` must require an accessible label.

### Initial Consumers

At minimum migrate:

- Settings.
- Onboarding.
- TitleBar.
- Banners.

### Do Not

- Introduce shadcn.
- Change click behavior while swapping class recipes.

---

## UI-002 — Structural Primitives

Create:

- `Overlay`
- `PanelHeader`
- `EmptyState`
- `Banner`
- `ListRow`

### Overlay

```text
bg-overlay
z-overlay
```

### Dialog Panel

```text
bg-raised
shadow-nb-md
rounded-nb-lg
z-dialog
```

### ListRow

Default compact height:

```text
h-[26px]
```

Selected:

```text
bg-selected
+
inset 2px left accent
```

Possible implementation:

```css
box-shadow: inset 2px 0 0 var(--nb-accent);
```

### EmptyState

Support:

- Title.
- Body.
- Optional action.

No artwork.

---

## UI-003 — Tooltips

**Priority:** P2  
**Dependencies:** UI-001

### Files / Surfaces

- Workspace rail.
- PreviewPane.
- Explorer header.

Use:

```text
@radix-ui/react-tooltip
```

which is already installed.

Keep existing `aria-label`s.

---

## UI-004 — Restore Safe Focus States

**Priority:** P0

### Files

- `SearchPanel`
- `CommandPalette`
- Explorer rename input

CodeMirror may remain visually specialized.

### Replace

Unsafe:

```text
outline-none
```

with a visible replacement such as:

```text
outline-none
focus-visible:shadow-[0_0_0_2px_var(--nb-focus)]
```

or use shared:

```text
.nb-focus
```

### Tests

- [ ] `a11y.spec.ts` passes.
- [ ] Keyboard Tab into Search visibly displays focus.

---

# 33. Phase 3 — Application Shell / Navigation

## LAY-001 — Quiet the Workspace Chrome

**Priority:** P1  
**Dependencies:** DS-002, UI-002

### Files

- `Workspace`
- `TitleBar`
- `TabBar`
- `StatusBar`
- `EditorPane` view-mode bar

### Steps

1. Rail + Sidebar use:
   ```text
   bg-sunken
   ```

2. Remove:
   ```text
   border-r
   ```
   between Rail and Sidebar.

3. Keep one deliberate separator between:
   ```text
   Sidebar ↔ Document
   ```

4. Reduce stacked `border-b` when adjacent bars already use distinct surfaces.

5. Suggested hierarchy:
   ```text
   Title → raised
   Tabs → sunken
   Document → bg
   ```

6. Pane resize separators remain:
   ```text
   w-px
   bg-line
   hover:bg-accent
   ```

### Do Not

Change:

- Panel size persistence.
- `Group`.
- `Panel`.
- Resize behavior.

---

## NAV-001 — Rail Selected State

**Priority:** P1  
**Dependencies:** UI-002, UI-003

### File

```text
Workspace.tsx
```

Specifically `SIDEBAR_TABS`.

### Treatment

Selected:

```text
bg-selected
+
accent inset bar
```

Preserve:

```text
aria-pressed
```

and names:

- Files.
- Search.
- Tags.
- Assistant.
- Backlinks.

---

## LAY-002 — TitleBar Vault Menu

**Priority:** P0  
**Dependencies:** UI-001

### File

```text
TitleBar.tsx
```

### Reuse

- `ipc.recentVaults`
- `pickFolder`
- `useVault.open`
- `useVault.close`

### Desired Behavior

Clicking the vault name opens a dropdown.

Menu includes:

```text
Recent vaults
Open folder…
Close vault
```

Clicking the title must **not** immediately close the Workspace.

### Accessibility

- Menu is labelled.
- Chevron is `aria-hidden`.
- Close vault is explicitly destructive.

### Tests

Add a component or Playwright test confirming:

1. Click vault name.
2. Workspace stays mounted.
3. Dropdown opens.

Journey tests must still reach `Sidebar`.

### Do Not

- Remove `data-tauri-drag-region` from drag spacers.
- Change the existing host `vault.close` command.

---

## LAY-003 — StatusBar Index Progress

**Priority:** P2

### Files

```text
StatusBar.tsx
apps/desktop/src/ipc/events.ts
```

### Steps

Subscribe to:

```text
INDEX_PROGRESS
```

Show:

```text
Indexing…
```

during active indexing.

Use a quiet idle state afterward.

Keep existing information such as:

- File/path.
- Line information.
- LF state.
- Save announcements.

Do not move:

- Trust.
- Styles.

to the StatusBar.

They belong with Preview.

---

## LAY-004 — Window Chrome

**Priority:** P3

Default action:

> **Skip.**

Optional later:

```text
titleBarStyle: Overlay
```

If implemented, verify:

- macOS traffic-light spacing.
- Windows.
- Linux.

---

# 34. Phase 4 — Core NoteBrowse Experience

## NOTE-001 — Explorer Rows + Recents

**Priority:** P1  
**Dependencies:** UI-002

### File

```text
Explorer.tsx
```

### Steps

Use:

- `PanelHeader`.
- `ListRow`.
- Consistent icon size `14px`.

Preserve:

- Tree keyboard navigation.
- Ignore-files footer.
- Drag-to-move.
- Existing note/folder operations.

---

## NOTE-002 — Tabs: Pin Affordance

**Priority:** P1

### File

```text
TabBar.tsx
```

### Keep

- Pin.
- Close.
- Middle-click.
- Dirty dot.

### Add

Accessible names that distinguish:

```text
Preview
vs
Pinned
```

Add tooltip to preview/unpinned tabs:

> Preview — double-click to pin

Active tab should visually blend into the editor background.

---

## NOTE-003 — Editor Empty / Loading + View Mode

**Priority:** P2

### File

```text
EditorPane.tsx
```

### Empty State

Use shared `EmptyState`.

Include:

```text
Mod+P
```

hint.

### View Mode

Use segmented Button treatment.

Preserve:

```text
aria-label="View mode"
```

and visible labels:

- Source.
- Preview.
- Split.

---

## NOTE-004 — Preview Chrome + Open in Editor

**Priority:** P1

### Files

```text
PreviewPane.tsx
PreviewHost.tsx
nav-stack.ts
```

Inspect `nav-stack.ts`; expose current preview path if necessary.

### Behavior

When:

```text
preview iframe path ≠ activePath
```

show:

```text
Open in editor
```

Invoke existing:

```text
openFile(..., { pinned: true })
```

### Preserve

Buttons named:

- Back.
- Forward.

Preserve:

```text
data-testid="preview-frame"
```

and:

```tsx
title={`Preview of ${path}`}
```

### Do Not

Automatically replace the editor tab every time a preview wikilink is clicked.

That would disrupt split-view reading workflows.

---

## SRCH-001 — Search Panel

**Priority:** P1

### File

```text
SearchPanel.tsx
```

### Add

Empty-query hint:

> Search titles and contents. Filters: `tag:` `path:` `ext:`

### Keep

Exact no-result text:

> No notes match.

Use:

- `ListRow`.
- Focus utility.
- Existing spinner.

---

## SRCH-002 — Command Palette

**Priority:** P1

### File

```text
CommandPalette.tsx
```

Modernize with:

- Overlay token.
- `shadow-nb-*`.
- Visible focus ring.
- Semantic z-index.

### Do Not Change

- Prefix behavior.
- Mode behavior.
- Arrow-key navigation.
- Enter handling.

Preserve:

```text
aria-label="Command palette"
```

---

## NOTE-005 — Backlinks Visual Quieting

**Priority:** P2

### File

```text
BacklinksPanel.tsx
```

Use `PanelHeader` for sections.

Keep unresolved-link note creation.

Preserve exact copy:

> No notes link here yet.

---

# 35. Phase 5 — Secondary Screens

## UI-005 — Onboarding

**Priority:** P1

### File

```text
Onboarding.tsx
```

Use primitives.

Add clear busy spinner state.

Preserve:

- Heading `NoteBrowse`.
- `Open folder…`
- `New vault…`
- Initialization alertdialog.
- Existing alert copy.
- `AGENTS.md` checkbox.

---

## UI-006 — Settings

**Priority:** P1

### File

```text
Settings.tsx
```

Use shared:

- Input.
- Select.
- Button.
- Overlay.

Flatten AI provider cards to one meaningful boundary instead of nested borders.

Preserve:

- Existing tabs.
- Existing AI labels.
- Existing Reset Appearance control.

The current accessibility test depends on that functionality.

---

## UI-007 — Agent Panel

**Priority:** P2

### File

```text
AgentPanel.tsx
```

Reduce nested decorative borders.

Keep stronger treatment around:

- Permission dialog/card.
- Proposal.
- Apply.
- Reject.
- Undo.

Add:

```text
aria-live="polite"
```

to transcript behavior.

Keep missing-key placeholder:

> Add an API key…

---

## UI-008 — TrustShield + StylesChip

**Priority:** P2

Style as:

```text
ghost chips
+
rounded-nb
```

Preserve:

- Existing menu structure.
- Revoke destructive action.

Do not move them to StatusBar.

---

## UI-009 — Toasts, Conflicts, Drafts

**Priority:** P2

Use shared Banner / raised styles.

Preserve conflict actions:

- Keep mine.
- Load theirs.
- Compare.

Toasts use:

```text
z-toast
```

---

# 36. Phase 6 — Responsive + Accessibility

## RESP-001 — `900×600` Pass

**Priority:** P2

Test manually or through Playwright:

```text
900×600
```

Verify:

- No horizontal overflow.
- Settings remains usable.
- Command Palette remains usable.
- Rail remains visible.

---

## A11Y-001 — Contrast, Live Regions, Names

**Priority:** P1  
**Dependencies:** UI-004, UI-007, DS-004

Run:

```text
a11y.spec.ts
```

Fix any new serious Axe failures.

Verify:

- Tooltips do not replace or steal accessible names.
- Agent announcements are useful.
- Streaming does not announce every token excessively.

If token streaming is noisy, announce message completion instead.

---

# 37. Phase 7 — Motion + Perceived Performance

## MOTION-001 — Motion Language

**Priority:** P2

Confirm:

```text
.nb-motion
```

no longer transitions every property.

### Do Not Add

- Framer Motion.
- Continuous glow.
- Decorative looping animation.

Reduced motion must continue collapsing transitions to approximately:

```text
0.01ms
```

---

## PERF-001 — Performance Budget

**Priority:** P1

Do not add:

- Web fonts.
- Another icon library.
- Shell-wide backdrop blur.
- Canvas effects.

Run:

```bash
pnpm --filter @notebrowse/desktop build
```

Avoid introducing any new dependency that adds approximately:

```text
1MB+
```

without strong justification.

---

# 38. Phase 8 — QA + Visual Regression

## QA-001 — Functional Tests

**Priority:** P1

### Relevant Files

```text
apps/desktop/e2e/app/a11y.spec.ts
apps/desktop/e2e/app/journey.spec.ts
Explorer tests
PreviewPane tests
ConflictBanner tests
settings.test.ts
```

### Add

Test that:

```text
clicking vault title
≠
closing Workspace
```

Optional:

- Search visible-focus test.

---

## QA-002 — Optional Screenshots

**Priority:** P3

Playwright:

```text
toHaveScreenshot
```

is optional because desktop/font rendering can be flaky in CI.

Prefer manual comparison to `QA-000`.

If snapshots are introduced:

```text
Dark
1280×820
```

only, with a reasonable:

```text
maxDiffPixelRatio
```

---

## QA-003 — Security / Visual CSS Contracts

**Priority:** P1 if DS-004 changes preview RGB values

Run:

```text
apps/desktop/e2e/security/sandbox.spec.ts
```

Preserve tests ensuring hostile vault CSS cannot hide or style application chrome.

---

# 39. Phase 9 — Final Polish

## POLISH-001 — Consistency Sweep

**Priority:** P1

Search for and clean remaining inconsistent patterns.

### Grep Candidates

```text
bg-black/25
text-white
outline-none
rounded 
shadow-lg
TriangleAlert
AlertTriangle
text-[10px]
```

Review all major surfaces:

- Onboarding.
- Workspace.
- Settings.
- Command Palette.
- Agent.

Ensure semantic primitives/tokens are consistently applied.

---

# 40. Critical Path

```text
QA-000
  ↓
DS-001
  ↓
DS-002
  ↓
DS-003
  ↓
FE-001
  ↓
UI-001
  ↓
UI-002
  ↓
UI-004
  ↓
LAY-001
  ↓
NAV-001
  ↓
LAY-002
  ↓
NOTE-001
  ↓
NOTE-002
  ↓
SRCH-001
  ↓
SRCH-002
  ↓
NOTE-004
  ↓
UI-005
  ↓
UI-006
  ↓
A11Y-001
  ↓
QA-001
  ↓
POLISH-001
```

## Parallel Work

`DS-004` may run in parallel after:

```text
DS-002
```

After shell completion:

- `LAY-003`
- `UI-007`
- `UI-008`
- `UI-009`
- `MOTION-001`

can proceed independently where file overlap permits.

---

# 41. Parallelizable Work

## After DS-001

Can parallelize:

```text
DS-003 typography
```

with:

```text
DS-002 surface refinement
```

## After UI-001

Onboarding and Settings primitive migration can proceed in parallel with:

- Explorer.
- Search.

## After LAY-001

StatusBar indexing:

```text
LAY-003
```

can proceed alongside:

```text
NOTE-*
```

## Avoid Parallel Conflict

Do not parallelize:

```text
LAY-002 TitleBar behavior
```

with extensive TitleBar cosmetic edits unless the merge strategy is clear.

---

# 42. Testing Strategy

## Static / Frontend

Run:

```bash
pnpm check
```

after each major phase.

This covers:

- Prettier.
- ESLint.
- `jsx-a11y`.
- TypeScript.
- Vitest.

## Rust

Run:

```bash
cargo test --workspace
```

when changing:

- Host theme behavior.
- Preview-related Rust code.
- Core preview rendering.

## Component Tests

Prioritize:

- Explorer.
- PreviewPane.
- ConflictBanner.
- Settings.
- IPC command wrappers.

## E2E

Run:

```bash
pnpm --filter @notebrowse/desktop exec playwright test \
  e2e/app/a11y.spec.ts \
  e2e/app/journey.spec.ts \
  e2e/app/agent.spec.ts
```

## Security

When preview CSS or sandbox-related behavior changes:

```bash
pnpm --filter @notebrowse/desktop exec playwright test \
  e2e/security/sandbox.spec.ts
```

## Keyboard Regression

Verify:

- Tab through Sidebar.
- Explorer remains one tab stop.
- Escape closes Palette.
- Escape closes Settings.
- Settings focus trap remains intact.

## Functional Regression

Verify:

- Search.
- `Mod+N` new note.
- Preview frame.
- AI write-only keys.
- Appearance reset.

---

# 43. Risk Register

| Risk | Impact | Mitigation |
|---|---|---|
| Redesign breaks Playwright roles/names | High | Preserve existing names; run a11y/journey every phase |
| Preview RGB tests fail | Medium | Update only if background hex changes |
| New tokens coexist with legacy classes | Medium | `POLISH-001` grep sweep |
| Overlay title bar breaks traffic lights/drag | High | Keep P3 / skip by default |
| Backdrop blur or motion hurts performance | Medium | Explicitly forbidden |
| Vault menu prevents users from closing vault | High | Preserve `vault.close` as explicit menu item |
| Dark primary-button contrast regresses | High | Use `--nb-accent-on`; verify ≥4.5:1 |
| Vault CSS escapes preview | Critical | Never apply vault CSS to application chrome |

---

# 44. Unknowns and Assumptions

## Non-Blocking

- Overlay title bar is not required.
- Default theme remains `system`.
- No mobile work is required.
- No Inter font file exists.
- Existing recent-vault IPC should be sufficient for the TitleBar switcher.
- Inspect `indexing.rs` for the exact index-progress payload before implementing `LAY-003`.

## Blocking

None for Phase 1.

If recent vaults cannot be opened directly from TitleBar using existing infrastructure, fall back to:

```text
Open folder…
Close vault
```

rather than inventing new backend architecture.

---

# 45. UI/UX Definition of Done

The modernization is complete when:

- [ ] Application chrome is consistently tokenized.
- [ ] Dark, Light, and High Contrast remain supported.
- [ ] Shared primitives replace repeated control class recipes.
- [ ] Workspace shell is visually quieter.
- [ ] Vault control behaves honestly as a menu/switcher.
- [ ] Search has visible focus.
- [ ] Command Palette has visible focus.
- [ ] Selected note rows are identifiable at a glance.
- [ ] Preview can hand navigation back to the editor.
- [ ] Empty states explain the next action.
- [ ] Axe serious/critical violations remain empty.
- [ ] Existing keyboard shortcuts remain functional.
- [ ] Preview sandbox remains intact.
- [ ] `pnpm check` passes.
- [ ] Targeted Playwright suites pass.
- [ ] No unrelated feature scope is introduced.

Explicitly not part of this modernization:

- Outline feature.
- Graph view.
- Mobile app.
- Authentication.

---

# 46. Master Implementation Checklist

## Phase 0

- [ ] `QA-000` — Visual baselines.

## Foundations

- [ ] `DS-001` — Token bridge.
- [ ] `DS-002` — Surface hierarchy.
- [ ] `DS-003` — System typography.
- [ ] `DS-004` — Preview color alignment.

## Primitives

- [ ] `FE-001` — `cn`.
- [ ] `UI-001` — Button/Input primitives.
- [ ] `UI-002` — Panel/List/Overlay primitives.
- [ ] `UI-003` — Tooltips.
- [ ] `UI-004` — Visible focus.

## Shell

- [ ] `LAY-001` — Quiet chrome.
- [ ] `NAV-001` — Rail selected state.
- [ ] `LAY-002` — Vault dropdown.
- [ ] `LAY-003` — Index progress.
- [ ] `LAY-004` — Skip unless justified.

## Notes / Search

- [ ] `NOTE-001` — Explorer.
- [ ] `NOTE-002` — Tabs.
- [ ] `NOTE-003` — Editor/view mode.
- [ ] `NOTE-004` — Preview handoff.
- [ ] `NOTE-005` — Backlinks.
- [ ] `SRCH-001` — Sidebar Search.
- [ ] `SRCH-002` — Command Palette.

## Secondary Screens

- [ ] `UI-005` — Onboarding.
- [ ] `UI-006` — Settings.
- [ ] `UI-007` — Agent.
- [ ] `UI-008` — Trust/Styles.
- [ ] `UI-009` — Toasts/Banners.

## Accessibility / Responsive / Motion

- [ ] `RESP-001`
- [ ] `A11Y-001`
- [ ] `MOTION-001`
- [ ] `PERF-001`

## QA / Polish

- [ ] `QA-001`
- [ ] `QA-002` — Optional.
- [ ] `QA-003`
- [ ] `POLISH-001`

---

# 47. Recommended Implementation Order

Follow the Critical Path from Section 40.

After token + primitive work, prioritize:

```text
LAY-002 — TitleBar vault menu
```

before purely cosmetic Explorer improvements.

It is currently the most severe UX misaffordance.

---

# 48. Gemini 3.8 Flash Implementation Instructions

You are executing the NoteBrowse UI/UX modernization plan.

## Execution Rules

Work in **roadmap ID order**.

Before editing each task:

1. Inspect the relevant files.
2. Understand the current behavior.
3. Preserve application logic unless the roadmap ID explicitly changes behavior.

Implement **one roadmap ID at a time**.

## Architecture Constraints

Do not rewrite:

- IPC architecture.
- Zustand data models for cosmetic reasons.
- Preview sandbox.
- Agent propose/apply/undo architecture.
- Vault security/path gates.

## Validation Cadence

After each roadmap ID:

- Run TypeScript type checking or the most relevant targeted tests.

After every phase:

```text
a11y.spec.ts
journey.spec.ts
```

must be run.

## Styling Rules

Use semantic:

```text
--nb-*
```

tokens.

Do not introduce one-off hex values directly in TSX.

## Dependencies

Do not add:

- shadcn.
- Framer Motion.
- Web fonts.
- Another icon library.
- Design-system packages unless absolutely unavoidable.

## Product Scope

Do not add:

- Mobile layout.
- New product surfaces.
- Authentication.
- New outline/graph features.
- Unrequested functionality.

## Build Discipline

Keep the application bootable throughout the modernization.

Do not claim an ID or phase is complete until its acceptance criteria are satisfied.

If the repository has changed since this plan was written:

> Preserve the intent of the roadmap rather than blindly applying stale line-level assumptions.

## Accessibility

Accessibility is a completion gate for every primitive.

Never remove focus rings without an equivalent visible replacement.

## Visual Rules

Do not:

- Use accent color as general body text.
- Add glow everywhere.
- Glass every panel.
- Hide Files/Search/Settings behind generic overflow menus.
- Lower compact Explorer density into marketing-style cards.

### Global UI Rules

Do not introduce:

```text
bg-black/25
```

Use semantic overlay tokens.

Do not use:

```text
text-white
```

as a one-off primary-button fix.

Use:

```text
text-accent-on
```

Do not use unsafe:

```text
outline-none
```

without `focus-visible` replacement.

Do not use bare:

```text
rounded
```

for application chrome.

Overlays must use tokens.

Preserve important:

- `data-testid` values.
- ARIA names.
- Playwright role/name contracts listed in Section 9.

---

# 49. First Implementation Task for Gemini 3.8 Flash

## ID: DS-001 — Complete the Token Bridge

### Objective

Make the existing:

```text
--nb-*
```

design system fully usable before restyling individual screens.

Add support for:

- Overlay.
- Accent-on text.
- Focus.
- Shadows.
- Motion properties.
- Z-index.
- Type tokens.
- Icon tokens.

Do **not** perform a broad component redesign in this task.

---

## Inspect First

```text
apps/desktop/src/styles/app.css

apps/desktop/src/styles/themes/light.css

apps/desktop/src/styles/themes/dark.css

apps/desktop/src/styles/themes/hc.css
```

---

## Required Changes

### 1. `@theme` Mappings

Expose semantic Tailwind mappings for:

```text
accent-on
overlay
focus
shadow-nb-sm
shadow-nb-md
shadow-nb-lg
```

Also establish the planned:

- Z-index scale.
- Typography scale.
- Icon scale.

### 2. Theme Variables

Add required values in:

```text
light.css
dark.css
hc.css
```

including:

```text
--nb-accent-on
--nb-overlay
```

### 3. Motion

Update:

```text
.nb-motion
```

so it explicitly transitions only:

```text
color
background-color
border-color
opacity
transform
box-shadow
```

Do not use:

```text
transition: all
```

or equivalent overly broad behavior.

### 4. Optional Focus Utility

If useful, add a semantic:

```text
.nb-focus
```

utility using:

```text
--nb-focus
```

---

## Do Not Change

Do not modify:

- Feature/component TSX, except possibly a comment-only reference if truly required.
- IPC.
- Settings default theme.
- `preview_base.css` — that belongs to `DS-004`.
- Font loading behavior.
- Inter through an actual font download.

---

## Verification Commands

Run:

```bash
pnpm --filter @notebrowse/desktop typecheck
```

Run the relevant Settings/theme Vitest:

```bash
pnpm exec vitest run apps/desktop/src/stores/settings.test.ts
```

Verify mapping exists:

```bash
grep -R -- "--nb-shadow-md" apps/desktop/src/styles
```

or equivalent repository search.

---

## DS-001 Acceptance Criteria

- [ ] `--nb-accent-on` exists in Light.
- [ ] `--nb-accent-on` exists in Dark.
- [ ] `--nb-accent-on` exists in High Contrast.
- [ ] `--nb-overlay` exists in Light.
- [ ] `--nb-overlay` exists in Dark.
- [ ] `--nb-overlay` exists in High Contrast.
- [ ] `@theme` exposes Accent-On.
- [ ] `@theme` exposes Overlay.
- [ ] `@theme` exposes Focus.
- [ ] `@theme` exposes `shadow-nb-*`.
- [ ] `.nb-motion` no longer transitions all properties.
- [ ] High Contrast shadow tokens resolve to `none`.
- [ ] High Contrast shadow values are actually exposed through Tailwind mappings.
- [ ] No broad component visual redesign occurred during this ID.
- [ ] Existing `data-theme` behavior is unchanged.
- [ ] Typecheck passes.
- [ ] Relevant tests pass.

---

## Next Task

After `DS-001`:

1. Execute `DS-002` if a small surface-hierarchy token adjustment is still required.
2. Otherwise proceed toward:
   ```text
   FE-001
   +
   UI-001
   ```

---

# TODO

1. [ ] **Phase 0:** Capture Dark / Light / High Contrast baselines at `1280×820` and Dark at `900×600`.

2. [ ] **DS-001:** Complete `--nb-*` token bridge:
   - Overlay.
   - Accent-on.
   - Shadows.
   - Focus.
   - Motion.
   - Z-index.
   - Typography/icon mappings.

3. [ ] **DS-002 / DS-003 / DS-004:**
   - Surface hierarchy.
   - System font stack.
   - Preview subtle-text AA fix.

4. [ ] **FE-001 + UI-001–004:**
   - `cn`.
   - Button.
   - Input.
   - ListRow.
   - EmptyState.
   - Focus rings.
   - Tooltips.

5. [ ] **LAY-001 / NAV-001 / LAY-002:**
   - Quiet application chrome.
   - Improve Rail selected state.
   - Replace TitleBar instant-close behavior with vault dropdown.

6. [ ] **NOTE-* + SRCH-*:**
   - Explorer.
   - Tabs.
   - Preview → Open in editor.
   - Sidebar Search.
   - Command Palette.

7. [ ] **Secondary UI + QA:**
   - Onboarding polish.
   - Settings polish.
   - Agent polish.
   - Accessibility gates.
   - Playwright gates.
   - `POLISH-001` consistency grep sweep.
