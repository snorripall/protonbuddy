# design-01-adoption - Work Plan

## TL;DR (For humans)
<!-- Fill this LAST, after the detailed plan below is written, so it summarizes the REAL plan. -->
<!-- Plain English for a non-engineer: NO file paths, NO todo numbers, NO wave/agent/tool names. -->

**Who this is for and what changes for them:** Linux Steam players get the supplied
sharp, dark library design with a readable light counterpart and the existing
configuration workflows intact.

**What you'll get:** A consistent native interface, locally bundled typography,
responsive game cards, explicit Steam Launch buttons and live configuration
filters with real counts.

**Why this approach:** Restyle the existing native application instead of rebuilding
it. Keep configuration status honest and add only the new features you selected.

**What it will NOT do:** No FPS-gain badges, separate Optimizer, search, sorting,
list view, web migration or replacement of the broader alpha work.

**Effort:** Large
<!-- Effort is exactly ONE band, never hours/days. Quick = single edit, minutes of agent work; Short = one focused change, a few files; Medium = multi-file feature in one session; Large = several waves, one long session; XL = multi-session or architectural work. A written duration is rewritten to a band. -->
**Risk:** Medium - shared native screens must retain their existing actions and
states while the alpha integration is being completed.
**Decisions to sanity-check:** Confirmed: Launch + filters, both themes, local fonts,
truthful Configured/Needs setup labels and bounded native verification.

Your next move: start execution separately after plan review and the relevant
alpha integration. Native capture access must be ready before GUI validation.
Full execution detail follows below.

---

> TL;DR (machine): Large, Medium risk; native reference adoption, both themes, explicit Steam launch and derived configuration filters; no implementation during planning.

## Scope
### Affected user and ideal state
<!-- From the draft ledger: who this touches and how they use the result, then one IS row per property with its reason, then one GAP row per difference with its reason. Every todo below closes a GAP row; ## Success criteria proves every IS row. -->
**Affected user:** Linux Steam players browsing actual installed games and
configuring them, and the maintainer executing this plan over an already-dirty
native Rust application. Players get the supplied visual language without losing
existing controls or being shown invented performance improvements.

| Row | Statement | Reason |
| --- | --- | --- |
| IS-1 | The native library matches the reference's dark rail, page strip, sharp cover-led cards, dense spacing and mono hierarchy. | The supplied screenshot is the visual contract. |
| IS-2 | Light mode remains readable and the chosen mode survives reload/restart; both modes use the same geometry and interaction rules. | The owner explicitly chose Keep both. |
| IS-3 | Launch requests Steam for only the chosen game; Configure remains independent; filters and counts reflect actual saved launch options. | The owner selected Launch + filters, not other proposed features. |
| IS-4 | Every currently delivered and retained alpha editor/upscaler/performance/library/settings workflow remains available with its real state and authority boundaries. | Styling must not replace or regress the broader alpha work. |
| IS-5 | Long titles, missing covers, empty/error/loading states, keyboard controls and compact windows remain usable without misleading status. | The reference shows only a populated desktop. |
| IS-6 | The executor can follow one bounded, reviewed queue, protect dirty work and produce native evidence plus cleanup receipts. | Planning approval is not implementation or proof of GUI behavior. |
| GAP-1 | Current colors, fonts, radii, sidebar and cards differ from the reference. | Tasks 1-3 establish and apply the contract. |
| GAP-2 | Light mode exists but the supplied reference is dark-only. | Tasks 1, 6 and 7 provide a semantic light counterpart and preserve persistence. |
| GAP-3 | No library filters or live partition counts exist. | Task 4 adds only the selected derived view behavior. |
| GAP-4 | Existing card actions only open the editor; no explicit Steam launch exists. | Task 5 adds a narrow validated URI handoff. |
| GAP-5 | No reference screens cover editor, upscalers or auxiliary pages. | Tasks 6-7 translate the same tokens onto the delivered controls, not invented screens. |
| GAP-6 | The reference omits loading/error/compact/accessibility cases and has inconsistent mock counts/FPS. | Tasks 2-7 and native verification cover those states without shipping mock data. |
| GAP-7 | Alpha UI integration is unfinished and shared files are dirty; native capture is not ready in this planning session. | Execution prerequisites and F1-F4 prevent conflicting work and false completion. |

### Must have

- Owner decisions, 2026-10-20: **Launch + filters now**, **both themes**, locally
  bundled licensed reference fonts, bounded **tests-after** plus native GUI QA.
  FPS-gain cards and standalone Optimizer are deferred. Search, alternate sorting,
  grid/list and Proton-GE filters are excluded.
- Keep Rust, GPUI **0.2.2**, gpui-component **0.5.1**, existing entities/events,
  async stores and commands/core mutation ownership. No crate upgrade.
- The reference packet is `/home/snorri/code/protonbuddy/design-01/`:
  `screen.png` is rendered truth; `code.html:100-106` gives the actual library
  geometry/content; its DESIGN.md supplies consistent semantic guidance.
  Its 200-220px rail prose, alternative palettes and radius defaults do not
  override the screenshot/HTML's 256px desktop rail and square cards.
- Preserve meaningful current card metadata: actual title, playtime when known,
  DLSS generation and saved mode. Retain an explicit labelled Configure action
  even though the screenshot uses a tune glyph. Never label editor navigation
  Launch. Preserve case-insensitive A-Z order.
- All / Configured / Needs setup: Configured means
  `launch_options.as_deref().is_some_and(|s| !s.trim().is_empty())`.
  These labels describe configuration, **not** optimization quality, runtime
  upscaling or measured improvement. Show this explanation next to the filters.
- Explicit Launch validates ASCII decimal, nonzero u32 app IDs and dispatches
  `steam://rungameid/<canonical-decimal-id>` through GPUI `cx.open_url`.
  Steam's current/default client handles the request. It is not account switching,
  a direct executable launcher, a process monitor, or a guarantee of game startup.
- Before implementation, update the existing root DESIGN.md with the accepted
  tokens and state contract, preserving its nonvisual behavior requirements.
  Use a small `src-tauri/src/ui/theme.rs` for the repeated theme application;
  no service/repository/component framework.

### Concrete visual contract

| Property | Required value |
| --- | --- |
| Dark canvas / rail | `#121316` / `#0d0e11` |
| Dark card / control / hover surfaces | `#1b1b1f` / `#1f1f23` / `#292a2d` |
| Dark text / secondary text | `#e3e2e6` / `#b9cbbc` |
| Dark primary / acceleration / caution | `#00ff9d` / `#00e3fd` / `#ffba38` |
| Dark primary foreground / neutral border | `#00391f` / `#3b4a3f` at restrained structural emphasis |
| Light canvas / rail / card / hover | `#f6f7f8` / `#eef1f3` / `#ffffff` / `#e5e9ed` |
| Light text / secondary / border | `#181c22` / `#4d5965` / `#c4cbd3` |
| Light primary / acceleration / caution | `#006b42` / `#006573` / `#8c5900` |
| Light filled primary foreground | `#ffffff`; use dark text on pale status washes, never neon-on-white |
| Corners / borders / depth | 0px cards, panels and action buttons; 1px borders; pill geometry only for switches/status dots; no decorative drop shadows |
| Fonts | Geist for body; JetBrains Mono for titles, labels, commands and numeric data |
| Type sizes | Page/card headings 18px/24px; body 13px/20px; labels 11px/14px; commands 12px/20px |
| Rail / page strip | 256px rail at viewport width >=1200px, otherwise 200px; 64px page strip; existing Games/Libraries/Performance/Settings routes |
| Content rhythm | 16px outer padding/gutters; 4px base rhythm; 12-20px panel padding |
| Grid | `available = viewport_width - rail_width - 32`; columns = max(1, floor((available + 16) / 336)); distribute remaining width equally with 16px gutters |
| Card media | 16:9 cover; square clipped boundary; title/metadata/actions below, not a fake FPS overlay |
| Interactive targets | At least 44px action height, visible focus and disabled state; text explains status independently of color |
| Scroll ownership | One library scroll region and one editor scroll region; rail/header stay anchored; no horizontal page scroll at 800px |

Use gpui-component theme roles for controls, including foregrounds, borders,
selected/hover/disabled/focus states and warnings/errors. Preserve the component
library's semantic danger states instead of replacing errors with green styling.
Uppercase structural labels, not game titles or user-supplied paths.

### Font provenance and delivery

Vendor these unmodified static TTF weights under `src-tauri/assets/fonts/` and
embed them with `include_bytes!` before the first application window:

| Family | Immutable upstream source | Files |
| --- | --- | --- |
| JetBrains Mono | `JetBrains/JetBrainsMono`, v2.304, commit `cd5227bd1f61dff3bbd6c814ceaf7ffd95e947d9` | `fonts/ttf/JetBrainsMono-{Regular,Medium,SemiBold,Bold}.ttf`; upstream `OFL.txt` |
| Geist | `vercel/geist-font`, v1.8.1, commit `e1f671c727f6de7e97c1e1d26dbb44f349c19459` | `fonts/Geist/ttf/Geist-{Regular,Medium,SemiBold,Bold}.ttf`; upstream `OFL.txt` and `LICENSE.txt` |

Preserve family-specific notices in distinct subdirectories and add a concise
provenance record with source commits and downloaded-file SHA-256 values.
Register bytes using `cx.text_system().add_fonts(...)`; no fontconfig installation,
runtime network request, Google Fonts, Material Symbols download or new crate.
Use existing native icons with labelled actions.

### Alpha integration and dirty-worktree boundary

This plan **does not supersede** `.omo/plans/protonbuddy-alpha-0-1.md`.
That plan owns coherent upscaler mutation, native FSR/OptiScaler UI, real libraries/
effective settings and basic benchmark integration. Its task chain is 2 -> 3 ->
4/5/6. Do not redo it here or accept historical checked boxes as current evidence.

Before touching a shared UI file, require its alpha integration to have landed
and its owning worker to be finished. In particular, editor/upscaler styling waits
for alpha task 4; libraries/settings and shell integration wait for alpha task 5;
Performance styling waits for alpha task 6. Task 1 can prepare assets/DESIGN.md
independently, but its shared startup/persistence edits follow the same ownership
rule. If a prerequisite is still open, report/subscribe to that exact dependency;
do not implement the alpha task or overwrite its work.

At execution bootstrap record `git status --short`, source SHA and a selective
diff inventory. Preserve all existing source/test edits, untracked plans and task
logs. Do not clean the worktree, import unaccepted sibling-worktree UI, stage
unrelated files, commit someone else's changes or require a clean checkout.
For a new worktree/PR, first ensure the accepted alpha changes exist in its source
baseline; do not assume uncommitted source changes are included by Git.

### Must NOT have (guardrails, anti-slop, scope boundaries)

- No implementation by this planner. Execution starts separately.
- No webview/React/Tauri conversion, new backend or service, new storefront,
  arbitrary executable path, shell interpolation, privilege escalation, automatic
  game launch, Save-then-launch, account switching or Steam Proton switching.
- No static sample game list, hardcoded game/library/filter counts, predicted/
  causal FPS claims, fake live telemetry or clock controls. Existing unavailable/
  unknown/unsupported states remain distinct.
- No standalone Optimizer destination, cloud sync, version updater, search,
  alternate sorting, grid/list toggle, new benchmark chart project, packaging
  work, CLI revival or unrelated concurrency/refactor campaign.
- No modification of the reference packet, user protocol handlers, host fonts,
  real game DLLs or real Steam launch options for design QA.
- No prose snapshots, brittle exact-pixel tests, new CI or distro/feature/crash
  matrix. Do not repeat alpha's full functional QA campaign.

## Verification strategy
> Zero human intervention - all verification is agent-executed.
- Test decision: **tests-after**, Rust's existing tests plus native GPUI scenarios.
  Add small behavioral regressions for filter partition/order/refresh and URI
  validation/action separation; extend the nearby UI unit-test modules. No tests
  pinning prose, colors, font filenames or unrelated settings text.
- Evidence root `E = .omo/evidence/design-01-adoption/`. Record commit/source
  fingerprint, exact invocation, assertion, outcome, screenshot path and paired
  cleanup receipt for every scenario. A future plan is not PASS evidence.
- Repository-required final checks, once after the last change, from `src-tauri/`:
  `cargo fmt --check`, `cargo check --locked`, `cargo clippy --locked`,
  `cargo test --locked`. Before builds, run LSP diagnostics on changed Rust files.
  Fix introduced failures; record demonstrably pre-existing failures unchanged.
- Run relevant existing UI tests per increment, not the entire matrix:
  `cargo test --locked --bin protonbuddy ui::state::tests`,
  `cargo test --locked --bin protonbuddy ui::app::persistence::tests`,
  `cargo test --locked --bin protonbuddy ui::game_edit_view::tests`,
  and the new `ui::games_view::tests`. Require nonzero matching tests.
- Use one native session per source increment needing visual feedback; capture
  after each visual change and look before making the next. Reuse unchanged
  evidence; the final native pass covers the final integrated build.

### Native QA prerequisites and exact action vocabulary

At execution, read `computer-use` and `visual-qa` skills. Probe
`computer({action:"capabilities"})`; require available capture, an accessible
display/window, authorized input and a usable stop mechanism before interaction.
The planning probe on this Wayland host returned capture=false/displayCount=0
and prompt-or-granted capture/input; no GUI QA was performed. It was closed.
Missing OS access is an execution setup prerequisite, not a waived criterion:
record it and stop native input. Do not bypass permission setup, install desktop
tools silently or substitute HTML/CLI output for the native screenshot.

Launch the actual built `protonbuddy` binary through `tool.monitor` with one owned
HOME/XDG fixture root and the same TMPDIR/runtime-cache environment for all child
commands. Use the existing alpha/test Steam fixture builders, not a fake UI.
Fixture values are fixed:

| App ID | Name | Steam launch options |
| --- | --- | --- |
| 480 | Configured Alpha | `gamemoderun %command%` |
| 481 | Empty Bravo | empty string |
| 482 | Missing Charlie | absent |
| 483 | Whitespace Delta with a Very Long Game Title That Must Not Hide Configure or Launch | three ASCII spaces |

Create corresponding installed manifests/directories under the owned synthetic
Steam root and one synthetic localconfig account. Seed only owned app data; never
copy credentials or write a real Steam config. Use the existing core schema and
fixture patterns in `src-tauri/tests/steam_context.rs`,
`src-tauri/tests/steam_context_authority.rs` and
`src-tauri/tests/common/steam_context.rs`.
Capture a fixture receipt with paths and expected IDs/options before launch.
Test fixture setup must make the real scanner return those four games; do not
replace the rendering data path with screenshots or a test-only product flag.
The existing common `account()` helper writes app 42 only: reuse its VDF shape,
not that hardcoded app. Under synthetic `userdata/1000/config/localconfig.vdf`
write these owned entries using the normal enclosing VDF sections:

```text
"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" {
  "480" { "LaunchOptions" "gamemoderun %command%" }
  "481" { "LaunchOptions" "" }
  "482" { }
  "483" { "LaunchOptions" "   " }
} } } } }
```

Use these literal native actions after observing the actual window:

```javascript
const win = await computer.window({ title: "Proton Buddy" });
await win.observe();
// One matching control must exist; assert length === 1 before pressing it.
const configured = await win.find({ role: "button", title: "Configured" });
await configured[0].press();
await win.screenshot();
```

Analogous concrete labels used below are `Games`, `Libraries`, `Performance`,
`Settings`, `All`, `Needs setup`, `Configure Configured Alpha`,
`Launch Configured Alpha`, `Switch to Light Mode`, `Switch to Dark Mode`.
Define these accessible names/IDs in implementation; they do not all exist today.
Keyboard scenarios use `await control.focus(); await win.press("enter")`, then
observe the result. If the app exposes no AX nodes, use the actual observed
screenshot and OS input, recording the concrete coordinates/keystrokes before
the action; never invent refs or claim an unavailable AX press happened.

Capture/inspect 1280px-wide dark mode against `design-01/screen.png`; check
1000x700 normal and 800x600 compact layouts in both themes. Resize through native
window-manager interaction available to the executor and record its exact action;
do not assume xdotool/wmctrl on Wayland or add a shipped window-size preference.
These are desktop windows, not a new browser/mobile product.

### Native launch observation, without changing handlers

Before the Launch scenario, arm a read-only session-bus observer through
`tool.monitor`:

```text
dbus-monitor --session "type='method_call',interface='org.freedesktop.portal.OpenURI',member='OpenURI'"
```

Capture the URI-bearing request for the single native click on
`Launch Configured Alpha`: `steam://rungameid/480`. Preserve the request and any
reply separately. If the platform uses a nonportal path, use an already-available
read-only native request observer for that actual dispatch and record its exact
invocation before clicking. Do not replace handlers, assume a PATH shim intercepts
GPUI, launch an unowned real game as a test, or add production telemetry/logging
for QA. If no request observer is available, this scenario is **unverified** and
execution cannot declare it PASS; resolve the observation prerequisite first.

An observed request proves request emission, not handler acceptance or game
startup. GPUI's `open_url` returns unit. No "Game started" success state is allowed.
Missing `steam`/`xdg-open` in a task shell is not proof of absent desktop handlers.
Keep help text explaining that Steam handles launching; do not invent failure
classification the API does not provide.

### Resource and state cleanup

Track every owned run root/cache, application PID, request observer and desktop
session when created. Subscribe before triggering observed actions; no fixed
sleeps, timing-luck assertions or polling in tests. Close only owned windows/
processes; verify PID exit, stop the observer and close the computer session.
Remove owned fixtures/caches only after processes exit, verify ENOENT, and retain
evidence plus accepted worktrees. Never wipe shared caches, user Steam state or
another worker's resources. No teardown receipt means no scenario PASS.

## Execution strategy
### Parallel execution waves
> Target 5-8 todos per wave. Fewer than 3 (except the final) means you under-split.

- **Wave 1, tasks 1-5:** theme foundation, shell, cards, filters and launch.
  Dependencies intentionally serialize shared files: 1 -> 2 -> 3 -> 4 -> 5.
  Do not spawn five workers to edit GamesView concurrently.
- **Final implementation wave, tasks 6-7:** editor/upscaling and auxiliary screens
  can run as two disjoint background visual-engineering lanes once theme/shell
  contracts and their alpha integrations are ready.
- **Lead ownership:** root DESIGN.md, module registration, shared shell/state,
  cross-lane integration and native GUI QA. Product-lane workers edit only their
  listed scopes. Use no team/framework for this mostly serial queue; two independent
  background tasks suffice for the final disjoint render scopes.
- **Execution tier:** HEAVY, because this changes an external launch integration,
  adds shared native theming and spans several UI modules. This does not change
  the planner's LIGHT artifact-only classification.

### Dependency matrix
| Todo | Depends on | Blocks | Can parallelize with |
| --- | --- | --- | --- |
| 1 | relevant alpha file owners finished | 2-7 | asset/provenance preparation only, outside shared files |
| 2 | 1; alpha shell/library integration | 3-7 | none touching shell |
| 3 | 2 | 4-5 | none touching GamesView |
| 4 | 3 | 5 | none touching GamesView |
| 5 | 4 | F1-F4 | 6/7 only after alpha ownership clearance |
| 6 | 1-2; alpha task 4 integrated | F1-F4 | 7, disjoint files |
| 7 | 1-2; alpha tasks 5-6 integrated | F1-F4 | 6, disjoint files |
| F1-F4 | all 1-7 and final evidence | handoff | each other, read-only except lead-owned native QA |

## Todos
> Implementation + Test = ONE todo. Never separate.
<!-- APPEND TASK BATCHES BELOW THIS LINE WITH edit/apply_patch - never rewrite the headers above. -->
- [ ] 1. Establish the native design contract, bundled fonts and both themes
  Recommended task executor category: visual-engineering - reference extraction and native theme/state styling.
  What to do / Must NOT do:
  - Inspect the supplied screenshot, HTML and both DESIGN.md files. Update root
    DESIGN.md first with the concrete contract above, reusable controls/states and
    accepted screenshot differences: truthful labels, Configure text and 44px targets.
    Preserve nonvisual Save/selection/VRAM/unknown-state requirements.
  - Add `src-tauri/src/ui/theme.rs`, register it in `ui/mod.rs`, and implement one
    `apply_design_theme(mode, window, cx)` entry point using the pinned Theme API.
    Apply selected mode, then semantic color/font/radius overrides. Use it from
    AppView initialization, async settings load and mode toggle. Do not let a later
    stock Theme::change reset custom tokens. Preserve persistence/coalescing logic.
  - Vendor/embed the specified eight TTFs and notices; register them in
    `ui/app/startup.rs` before opening the first window. Handle registration failure
    through startup's error path, not silent fallback or runtime downloading.
  - Preserve native gpui-component controls. Record default/hover/focus/pressed/
    disabled/loading/selected/error states in DESIGN.md; demonstrate them through
    the real existing controls and owned fixture state, not a permanent showcase app.
  Closes: GAP-1, GAP-2, GAP-6.
  Parallelization: Wave 1 | Blocked by: shared alpha ownership clearance | Blocks: 2-7.
  References (executor has NO interview context - be exhaustive):
  - `/home/snorri/code/protonbuddy/design-01/screen.png`, `code.html:1-106`,
    `DESIGN.md:1-210`; root `DESIGN.md:1-85`.
  - `src-tauri/src/ui/app.rs:43-55`; `ui/app/persistence.rs:8-58`;
    `ui/app/startup.rs:27-58`; `ui/mod.rs`.
  - Pinned crate `gpui-component-0.5.1/src/theme/mod.rs:41-79,167-180`;
    `gpui-0.2.2/src/text_system.rs:104-106`. Use local pinned source, not newer docs.
  Acceptance criteria (agent-executable):
  - No new Cargo dependency; both font families resolve from embedded bytes.
    Theme survives async load, dark/light toggles and restart. Neutral/default,
    hover/focus and disabled controls remain distinguishable in both modes.
  - `cargo test --locked --bin protonbuddy ui::app::persistence::tests` and LSP
    diagnostics pass. No prose/token-value snapshot tests.
  QA scenarios (name the exact tool + invocation):
  - Happy Q1H: native `Settings` -> `Switch to Light Mode` via win.find/press;
    screenshot, close/restart the same isolated app, screenshot again. PASS iff
    light theme persists with Geist body/JetBrains Mono headings and no stock-theme
    flash/reset after settings settle. Evidence `E/task-1-theme.md` plus image paths.
  - Failure/edge Q1E: launch with an owned malformed settings JSON file containing
    just `{`, then attempt keyboard activation of `Switch to Light Mode` or
    `Switch to Dark Mode`, whichever is rendered. PASS iff settings-load failure
    remains visible and editing stays disabled. Restore valid owned settings and
    inspect a caution/error control in both modes. This is persistent failure,
    not a timing-luck attempt to catch a loading frame. Evidence
    `E/task-1-theme-states.md`.
  Commit: Y | `feat(ui): adopt design-01 theme and bundled typography`

- [ ] 2. Translate the shell rail and page headers without changing routes
  Recommended task executor category: visual-engineering - native shell geometry and navigation fidelity.
  What to do / Must NOT do:
  - Restyle `ui/app/navigation.rs` and the root composition in `ui/app.rs` with
    reference brand, responsive rail, route icons/labels, active treatment and page
    strip. Keep Games/Libraries/Performance/Settings and existing GameEdit navigation.
  - Use real discovered-game counts where the store has data; omit unknown counts.
    Show a library count only if delivered alpha library state supplies it; never
    hardcode 15, 5 or a fake activity/health dot.
  - No Optimizer route, duplicate editor, app version picker or new dashboard.
    Keep one page header per route; adjust the route views in subsequent tasks.
  - Add visible keyboard focus and accessible names; do not remove dialog layers.
  Closes: GAP-1, GAP-5, GAP-6.
  Parallelization: Wave 1 | Blocked by: 1 and relevant alpha shell/library integration | Blocks: 3-7.
  References (executor has NO interview context - be exhaustive):
  - Reference `code.html:100` and `screen.png`.
  - `src-tauri/src/ui/app.rs:23-39,114-174`;
    `ui/app/navigation.rs:9-109`; `ui/app/consent.rs`;
    `.omo/plans/protonbuddy-alpha-0-1.md` task 5.
  Acceptance criteria (agent-executable):
  - All existing route destinations and dialogs remain reachable; selected route
    is visible in both modes. At 1280px rail is 256px; at 1000/800 it is 200px.
    No decorative badge promises data not available from the delivered store.
  - Existing state/persistence tests and changed-file diagnostics pass.
  QA scenarios (name the exact tool + invocation):
  - Happy Q2H: press native buttons `Games`, `Libraries`, `Performance`, `Settings`,
    screenshot each; use keyboard Enter on `Games`. PASS iff each correct screen
    opens once, active route matches and there is one header. Evidence
    `E/task-2-shell.md`.
  - Edge Q2E: resize the actual window to 800x600, repeat those route presses and
    open/dismiss the existing consent dialog using owned consent state. PASS iff
    rail labels, header and dialog actions remain visible/reachable with focus
    returned on dismissal. Evidence `E/task-2-shell-compact.md`.
  Commit: Y | `feat(ui): translate native shell to design-01`

- [ ] 3. Rebuild responsive library cards and preserve all discovery states
  Recommended task executor category: visual-engineering - reference-led native card layout with state fidelity.
  What to do / Must NOT do:
  - Restyle `ui/games_view.rs` using the exact grid/media/spacing contract.
    Replace rounded surfaces, put semantic status above the cover, preserve real
    title/playtime/DLSS/saved-mode metadata and render a full-width action row.
  - Preserve existing card-to-editor behavior and a labelled Configure action.
    Do not ship a dead Launch control; task 5 adds it when it actually works.
  - Use current async covers/cache and title placeholder. Preserve Idle, Loading,
    Error, Loaded-empty, Loaded-cached while scanning and cached-refresh failure;
    do not hide a scan error behind attractive cards or replace it with zero data.
  - Give Configure per-game accessible names, including
    `Configure Configured Alpha`, and stable `configure-<id>` IDs. Metadata wraps
    or truncates with a way to inspect the full title; no forced horizontal scroll.
  Closes: GAP-1, GAP-5, GAP-6.
  Parallelization: Wave 1 | Blocked by: 2 | Blocks: 4-5.
  References (executor has NO interview context - be exhaustive):
  - Reference `code.html:104-106`, `screen.png`;
    `src-tauri/src/ui/games_view.rs:20-100,103-239,280-387`;
    `ui/state.rs:5-110,175-200`; root DESIGN.md.
  Acceptance criteria (agent-executable):
  - 1280px reference composition has three equal columns and 16px gaps; normal/
    compact windows reflow without clipped controls. No fake FPS badges or lost
    card metadata. Covers still load in the background with a readable fallback.
  - `cargo test --locked --bin protonbuddy ui::state::tests` passes; no A-Z
    regression or new scan/cover backend.
  QA scenarios (name the exact tool + invocation):
  - Happy Q3H: native `Games`, then `Configure Configured Alpha`; screenshot grid
    before and editor after. PASS iff the card geometry follows the reference and
    the correct game opens without losing metadata. Evidence `E/task-3-cards.md`.
  - Failure Q3E: launch the actual app with an owned empty library, then the four-
    game fixture with its long fourth title and a missing/broken cached cover;
    trigger a refresh with an unavailable owned Steam root after cache load.
    PASS iff empty, cover fallback and cached-refresh-error presentations are
    distinct, the long title never hides the 44px actions at 800x600, and cached
    cards remain reachable. Evidence `E/task-3-library-states.md`.
  Commit: Y | `feat(ui): adopt responsive reference library cards`

- [ ] 4. Add truthful configuration filters and derived counts
  Recommended task executor category: deep-low - small view-state behavior with deterministic regression coverage.
  What to do / Must NOT do:
  - Add `LibraryFilter::{All, Configured, NeedsSetup}` to GamesView and one shared
    predicate for filtering/badges/counts. Keep this state in the view; do not
    change discovery, database schema, saved config or global A-Z sorting.
  - Add real buttons with stable IDs `filter-all`, `filter-configured`,
    `filter-needs-setup`, accessible labels `All`, `Configured`, `Needs setup`
    and visible counts. Counts always partition the full current loaded library,
    not the already-filtered subset; unknown/loading counts are not fake zeros.
  - Preserve filter selection across refresh/navigation while that GamesView
    exists. Recompute results/counts on store updates. Show filtered-empty text
    separately from no discovered games and preserve refresh errors.
  - Add nearby meaning help and matching card badge language. No search, new sort,
    view selector, performance score or claim that nonempty options are verified.
  Closes: GAP-3, GAP-6.
  Parallelization: Wave 1 | Blocked by: 3 | Blocks: 5.
  References (executor has NO interview context - be exhaustive):
  - Reference `code.html:104,112-168` (visual inspiration, not executable logic:
    its absent search input breaks the handler).
  - `src-tauri/src/ui/games_view.rs:110-145,280-387`;
    `ui/state.rs:24-26,36-109,175-200`; `models.rs:4-19`.
  Acceptance criteria (agent-executable):
  - Unit cases use absent/empty/whitespace/nonempty options. Assert exact ID
    membership/order, disjoint partitions, full counts and recomputation after
    changing a saved value. Expected values are fixed independently of output.
  - `cargo test --locked --bin protonbuddy ui::games_view::tests` runs the new
    filter cases; state sorting tests remain green.
  QA scenarios (name the exact tool + invocation):
  - Happy Q4H: native buttons `All`, `Configured`, `Needs setup`, both pointer and
    focus/Enter. PASS iff fixture counts are **4 / 1 / 3**, Configured contains
    only ID 480, Needs setup contains 481/482/483 in A-Z order, badges agree and
    nothing launches. Evidence `E/task-4-filters.md`.
  - Edge Q4E: through the existing owned-fixture editor remove ID 480's options,
    Save and return/refresh with Configured selected. PASS iff counts become
    **4 / 0 / 4**, selection remains Configured and filtered-empty is shown,
    not a missing-library error. Evidence `E/task-4-filter-refresh.md`.
  Commit: Y | `feat(games): add configuration filters with live counts`

- [ ] 5. Add isolated explicit Steam launch actions
  Recommended task executor category: deep-low - narrow external URI handoff and input validation.
  What to do / Must NOT do:
  - Keep a small `steam_launch_uri(&str) -> Option<String>` helper beside the
    GamesView action, requiring ASCII digits, nonzero u32 and canonical decimal.
    Validate at this system boundary; no shell or arbitrary path.
  - Add labelled native Launch buttons with stable IDs `launch-<id>` and accessible
    names such as `Launch Configured Alpha`, using the reference primary treatment.
    Invoke `cx.open_url(&uri)` only for deliberate Launch activation. Stop event
    propagation so Launch cannot also open the editor; Configure cannot launch.
  - Invalid IDs produce a disabled action and readable reason. Keep Steam handoff
    help; do not invent success/error results from the unit-returning API.
    No Save, config mutation, process management, account selection or auto-launch.
  - Extend nearby UI behavior tests for canonicalization/rejection and the actual
    action/listener paths, with independent Configure/Launch side-effect assertions.
    GPUI last-URL state proves the URI value, not invocation count.
  Closes: GAP-4, GAP-6.
  Parallelization: Wave 1 | Blocked by: 4 | Blocks: F1-F4.
  References (executor has NO interview context - be exhaustive):
  - Reference `code.html:106`; `src-tauri/src/ui/games_view.rs:145-155,229-239`;
    `ui/app.rs:67-73,96-137`; `models.rs:4-19`.
  - Pinned `gpui-0.2.2/src/app.rs:1077-1080,1712`;
    `src/platform/linux/platform.rs:283-285`; native observation contract above.
  Acceptance criteria (agent-executable):
  - `"000480"` yields `steam://rungameid/480`; reject `""`, `"0"`,
    `"4294967296"`, `"+480"` and `"480;anything"`. Invalid IDs never dispatch.
  - Configure opens only the editor; Launch emits only the validated handoff.
    Filter/navigation changes do not dispatch. `ui::games_view::tests` passes.
  QA scenarios (name the exact tool + invocation):
  - Happy Q5H: arm the read-only request observer before native
    `Launch Configured Alpha` activation. PASS iff the emitted request contains
    exactly `steam://rungameid/480`, the app stays on Games and owned config
    fingerprints are unchanged. Record request/reply separately; no startup claim.
    Evidence `E/task-5-launch.md` and observer transcript.
  - Failure/isolation Q5E: native `Configure Configured Alpha` by pointer and
    focus/Enter, then filter/nav changes, while observer remains armed. PASS iff
    Configure opens that editor, no launch request accompanies those actions,
    and no Save/file mutation occurs. Invalid-ID behavior is covered by the actual
    listener regression, not an impossible installed-manifest fixture.
    Evidence `E/task-5-action-isolation.md`.
  Commit: Y | `feat(games): add explicit Steam launch actions`

- [ ] 6. Apply the design language to editor and upscaling controls
  Recommended task executor category: visual-engineering - dense native configuration layout with preserved state semantics.
  What to do / Must NOT do:
  - Restyle only delivered editor/upscaling render sections in
    `ui/game_edit_view.rs`, `ui/dlss_panel/view.rs` and `ui/dlss_panel/details.rs`.
    Read alpha-delivered equivalent render files first if those sections moved;
    change the actual render owner, not a duplicate obsolete path.
  - Apply square section enclosures, mono headings/command well, readable body
    text, semantic toggles/tiles and reflowing custom-option columns.
    Preserve one scroll region and 44px actionable targets.
  - Preserve existing automatic inspection/acquisition, pending-vs-installed
    choices, explicit Save/Restore, all-copy/path semantics, unknown quality mode,
    GPU support/guidance and reported-VRAM 512 MiB steps/Off/reset.
    Retain alpha FSR/OptiScaler/recovery controls when delivered.
  - No change to lifecycle/command mutations, version catalog, selection policy,
    custom launch-token handling or conflict/recovery meaning. Avoid decorative
    styling of an error as success.
  Closes: GAP-1, GAP-2, GAP-5, GAP-6.
  Parallelization: Final implementation wave | Blocked by: 1-2 and alpha task 4 integration | Blocks: F1-F4 | Can parallelize with: 7.
  References (executor has NO interview context - be exhaustive):
  - Reference DESIGN.md:154-210; root DESIGN.md behavior clauses.
  - `src-tauri/src/ui/game_edit_view.rs:653-755,914-1148,1322-1538,1543-1755`;
    `ui/dlss_panel/view.rs:15-190`; `ui/dlss_panel/details.rs:7-62`;
    `ui/dlss_panel.rs:57-198`; alpha plan tasks 3-4.
  Acceptance criteria (agent-executable):
  - No core/action-function behavior changes. Save/Restore/conflict/error controls
    remain reachable at 800x600; commands and DLL paths do not force page overflow.
  - Existing editor tests plus delivered alpha editor regression tests and
    changed-file diagnostics pass. No new tests for copied prose/styles.
  QA scenarios (name the exact tool + invocation):
  - Happy Q6H: native `Configure Configured Alpha`; inspect Graphics/Boosters/
    Upscaling/VRAM/custom options at normal and compact sizes in both themes.
    Use owned-fixture VRAM increase/reset and existing option add/remove, then
    inspect the actual generated launch text. PASS iff controls are reachable,
    values change correctly and the single scroll region behaves. Evidence
    `E/task-6-editor.md`.
  - Failure Q6E: render an existing owned-fixture pending/download-error or
    unsupported/unknown upscaler state and a conflict/recovery panel; keyboard-
    focus its existing secondary action. PASS iff explanation/action/focus remain
    visible without implying a successful Save or uniform installed state.
    Do not repeat alpha's entire DLL mutation campaign. Evidence
    `E/task-6-editor-states.md`.
  Commit: Y | `feat(ui): restyle editor and upscaling surfaces`

- [ ] 7. Restyle auxiliary pages and finish both-theme continuity
  Recommended task executor category: visual-engineering - consistent existing-screen styling without new product workflows.
  What to do / Must NOT do:
  - Apply the same tokens/header/section treatment to delivered Performance,
    Libraries and Settings rendering: `ui/performance_view.rs`,
    `ui/app/settings_view.rs`, and the delivered Libraries render owner.
    If alpha task 5 moved Libraries out of navigation.rs, edit that delivered file,
    not the old hardcoded placeholder. Coordinate shell changes with the lead.
  - Preserve real values, consent, theme/persistence messages and delivered basic
    benchmark controls. Unknown metrics stay unavailable, not zero or an FPS gain.
    No extra dashboard/chart/history project or fabricated library entries.
  - Preserve empty/busy/error states, keyboard reachability, labels and compact
    layout in both modes. Do not undertake the known unproven stale-Performance
    completion concern as a styling refactor; report a reproduced blocker if found.
  Closes: GAP-1, GAP-2, GAP-5, GAP-6, GAP-7.
  Parallelization: Final implementation wave | Blocked by: 1-2 and alpha tasks 5-6 integration | Blocks: F1-F4 | Can parallelize with: 6, disjoint render files.
  References (executor has NO interview context - be exhaustive):
  - `src-tauri/src/ui/performance_view.rs:20-110,264-517,546-597`;
    `ui/app/settings_view.rs:6-41`; `ui/app/navigation.rs:78-109`
    (old placeholder location, not a requirement to retain it);
    `ui/app/persistence.rs:8-83,94-142`; alpha plan tasks 5-6.
  Acceptance criteria (agent-executable):
  - Existing/delivered controls and data remain intact; no hardcoded Steam/Epic/
    GOG rows or mock count introduced. Both-theme save/error text is readable.
  - Existing persistence tests, relevant delivered view tests and changed-file
    diagnostics pass. Normal repository checks are reserved for the final pass.
  QA scenarios (name the exact tool + invocation):
  - Happy Q7H: native `Libraries`, `Performance`, `Settings` at 1000x700, then theme
    toggle and repeat at 800x600. Exercise one existing nonmutating benchmark
    selection/detail action and inspect real library data. PASS iff pages match
    the shared design language and preserve those actions/data. Evidence
    `E/task-7-auxiliary.md`.
  - Failure Q7E: owned empty benchmark/library state; after valid settings load,
    remove write permission from the owned settings parent and toggle the theme
    once each way. PASS iff actual settings writes fail visibly in both modes,
    recovery remains reachable, no invented metrics appear and consent stays
    explicitly opt-in. Restore permission before teardown. Evidence
    `E/task-7-auxiliary-states.md`.
  Commit: Y | `feat(ui): align auxiliary screens with design-01`

## Final verification wave
> Runs in parallel after ALL todos. ALL must APPROVE. Surface results and wait for the user's explicit okay before declaring complete.
- [ ] F1. Plan compliance audit
  Verify every selected behavior and guardrail against the final diff and task
  evidence. Check alpha prerequisites, dirty-worktree ownership, seven task
  deliveries and no deferred feature leakage. Record `E/final-compliance.md`.
- [ ] F2. Code quality review
  Review the diff, diagnostics and final `cargo fmt --check`, `cargo check --locked`,
  `cargo clippy --locked`, `cargo test --locked` exits. No suppressed warnings,
  skipped tests, shell interpolation, foreground I/O or duplicated mutation
  authority. Record `E/final-rust-checks.md`, distinguishing pre-existing issues.
- [ ] F3. Real manual QA
  Lead runs Q1-Q7 against the final integrated native build, reusing unchanged
  scenario evidence only where inputs truly did not move. Capture dark reference
  width, both themes normal/compact, filters, independent Launch/Configure, one
  retained editor failure and auxiliary empty state. Include observer and cleanup
  receipts. Record `E/final-native.md`. Missing capture/observer is not PASS.
- [ ] F4. Ideal-state fidelity
  Compare the actual native captures and behavior 1:1 to IS-1 through IS-6.
  Explain intentional reference differences; reject a screenshot-perfect mock,
  missing metadata/state, fake FPS/counters or inaccessible compact actions.
  Record `E/final-fidelity.md`. Shortfalls become scoped fixes and rerun affected
  evidence, not notes declaring the plan fulfilled.

## Commit strategy

One buildable verified implementation increment per numbered task, staged
selectively. Read `git log --oneline -20` and `git log -5 -- <touched paths>` before
composing each message; observed history uses `feat(scope): imperative`.
Use the listed subjects as intent, adapting scope spelling to current history.
Do not commit another worker's pre-existing source edits as part of styling.

Before each commit run the focused tests/diagnostics and relevant native scenario;
no WIP/no-op commits. Final commit footer:
`Plan: .omo/plans/design-01-adoption.md`. Never change user work to obtain a clean
status. No push, PR creation, publishing or merge is authorized by this plan.

## Success criteria
> One row per IS row. The plan is complete only when every IS row has a delivering todo and a proving QA scenario; F4 checks the delivered behavior against these rows 1:1, and a shortfall becomes new `- [ ] N.` rows, never a note.
| IS | Delivering todo(s) | Proving QA scenario | Evidence |
| --- | --- | --- | --- |
| IS-1 | 1-3, 6-7 | Q1H, Q2H, Q3H, Q6H, Q7H; final reference comparison | E/task-{1,2,3,6,7}-*.md; E/final-fidelity.md |
| IS-2 | 1, 6-7 | Q1H restart, Q1E, Q6H/Q7H both-theme compact checks | E/task-1-theme*.md; E/task-6-editor.md; E/task-7-auxiliary.md |
| IS-3 | 4-5 | Q4H=4/1/3, Q4E=4/0/4, Q5H exact native URI, Q5E action isolation | E/task-4-*.md; E/task-5-*.md |
| IS-4 | 2-3, 6-7 | Q2H/Q3H existing navigation, Q6H/Q6E retained editor states, Q7H data/actions | E/task-{2,3,6,7}-*.md; E/final-compliance.md |
| IS-5 | 2-7 | Q2E/Q3E/Q4E/Q5E/Q6E/Q7E, keyboard and compact checks | E/task-{2,3,4,5,6,7}-*.md; E/final-native.md |
| IS-6 | 1-7, F1-F4 | prerequisite receipts, final Rust checks, native evidence and resource teardown | E/final-{compliance,rust-checks,native,fidelity}.md |

The table describes future execution evidence, not results already obtained by
this planner. Planning review and its digest-bound receipt are recorded separately
in `.omo/drafts/design-01-adoption.md`.
