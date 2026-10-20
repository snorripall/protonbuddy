---
slug: design-01-adoption
status: reviewed
intent: clear
review_required: true
plan_path: .omo/plans/design-01-adoption.md
plan_sha256: d36e59d2bfe6bd261f944e23358be3aaff1606800bf14c2b8a319a76b7fa6372
review_round_id: design-01-round-1-a121ab59-d07d-4c2f-9b30-91a3e5de1ae5
review_round_status: approved
phase: handoff
review_round_limit: 5
pending-action: user may start execution separately after alpha and native-QA prerequisites
review:
  plan_reviewer:
    status: approved
    workspace_root: /home/snorri/code/protonbuddy/protonbuddy
    runtime_home: /home/snorri/.omo/agent/runtime/599a2a2dfad737d9-23bb1f3085cf
    target: .omo/plans/design-01-adoption.md
    round_id: design-01-round-1-a121ab59-d07d-4c2f-9b30-91a3e5de1ae5
    plan_sha256: d36e59d2bfe6bd261f944e23358be3aaff1606800bf14c2b8a319a76b7fa6372
    launch_id: 071ebd4d-a1a4-4d94-8e5a-a0a9a25118d2
    session: st_01a15916
    result: OKAY
approach: Translate design-01 into the existing native GPUI UI, preserve current workflows, and add only owner-selected new behavior.
---

# Draft: design-01-adoption

## Affected user and ideal state
<!-- Who this output touches (a customer, another programmer, a program or agent consuming it - often more than one) and how each uses it today and will use it after. -->
<!-- IS-n | property of the ideal state: nothing snags, feels odd, regresses, or degrades for them | reason -->
<!-- GAP-n | difference between IS-n and today | reason | closed by todo(s) -->

Affected users: Linux Steam players browsing their actual games and editing
per-game options; the maintainer and downstream executor applying this plan to a
heavily dirty native Rust codebase.

| ID | Ideal property | Reason |
| --- | --- | --- |
| IS-1 | The native library visibly matches the supplied dark, sharp, dense reference: command rail, page strip, cover-led cards, mono hierarchy and emerald/cyan/amber roles. | The supplied screenshot is the requested visual contract. |
| IS-2 | Existing editor, DLSS/FSR/OptiScaler, launch-option, VRAM, performance, library and settings workflows remain available with truthful loading/error/unknown states. | Visual adoption must not drop capabilities or claim unsupported results. |
| IS-3 | Every genuinely new behavior is individually selected by the owner, with explicit now/later disposition. | The owner requested feature choice before the plan is finalized. |
| IS-4 | Long names, unavailable covers, empty libraries, keyboard use and compact Linux windows remain usable. | The screenshot shows only populated desktop happy state. |
| IS-5 | A reviewed executor-ready plan closes every accepted gap without touching unrelated dirty work or implementing anything during planning. | This session is ulw-plan, not implementation. |

| ID | Current gap | Reason / intended resolution |
| --- | --- | --- |
| GAP-1 | Current theme/radii/type/200px sidebar/card footer differ from the reference. | Translate reference tokens and geometry to GPUI, not HTML/webview. |
| GAP-2 | Reference has new Launch, filter tabs, FPS uplift and Optimizer navigation beyond current behavior. | Obtain owner selection; do not fabricate static mock content. |
| GAP-3 | Reference JS mentions search/sort/grid-list controls absent from its actual markup. | Present separately as optional, incomplete design ideas. |
| GAP-4 | Reference supplies no editor/performance/settings screenshots, state inventory or compact-window capture. | Apply its design language to existing controls without speculative workflows; specify native real-surface QA. |
| GAP-5 | Reference DESIGN.md and HTML disagree on palette/rail/radii; current app supports light and dark. | Use the screenshot and HTML as library geometry truth; ask the owner about theme scope before approval. |
| GAP-6 | Approved alpha plan has unfinished workflow integration and explicitly excludes automatic launch/rich dashboards. | Record dependency/override precisely; design plan does not replace or silently expand alpha implementation. |

## Components (topology ledger)
<!-- Lock the SHAPE before depth. One row per top-level component that can succeed or fail independently. -->
<!-- id | outcome (one line) | status: active|deferred | evidence path -->

| ID | Independently verifiable outcome | Status | Evidence |
| --- | --- | --- | --- |
| C1 | Reference-derived native tokens, theme and reusable control styling | active | design-01/DESIGN.md; root DESIGN.md |
| C2 | Native shell, rail, page headers and route preservation | active | ui/app.rs; ui/app/navigation.rs |
| C3 | Library card/grid presentation, explicit Steam Launch and live status filters/counts | active, owner-selected | ui/games_view.rs; design-01/code.html:100-106 |
| C4 | Existing editor/upscaling/performance/settings visual continuity | active | ui/game_edit_view.rs; ui/dlss_panel/; ui/performance_view.rs |
| C5 | Native desktop QA, focused regressions and executor handoff | active | future plan QA ledger |

## Open assumptions (announced defaults)
<!-- Record any default you adopt instead of asking, so the user can veto it at the gate. -->
<!-- assumption | adopted default | rationale | reversible? -->

- Native stack: explored. Keep Rust GPUI 0.2.2 and gpui-component 0.5.1
  (`src-tauri/Cargo.toml:32-33`); reference HTML is source material only.
- Audience: explored. Existing Linux Steam desktop users; include compact/handheld
  layout, not a new web/mobile product.
- Budget: defaulted. No paid services, new backend or additional product crate.
- Scale: defaulted. Existing real Steam libraries; no synthetic 1,000-game campaign.
- Distribution: explored. Preserve owner's binary-archive alpha decision; no
  packaging work in a visual adoption plan.
- Test strategy: proposed tests-after, focused behavior regressions where existing
  test placement supports them, bounded native visual QA; no prose/pixel pin tests.
- Reference priority: screenshot + HTML define rendered library appearance;
  reference DESIGN.md supplies semantic guidance where consistent. Record numeric
  contradictions rather than mixing incompatible token sets.

## Findings (cited - path:lines)

- Reference `code.html:100` supplies Games, Optimizer, Libraries, Performance,
  Settings; Games count 15 and Libraries count 5 are hardcoded.
- Reference `code.html:104-106` supplies All/Optimized/Needs Tweak and 12 game cards,
  Launch buttons, tune buttons and FPS uplift labels. Counts 12/5/7 disagree with
  card statuses (six optimized and six untuned); do not ship mock counts.
- Reference `code.html:112-200` queries search/sort/grid-list elements not present
  in the markup. These are not visible finished design requirements.
- Viewed `screen.png` directly through read: 1280px-wide reference, approximately
  256px rail, three 320px cards, 16px gutters, 64px shell heading and square edges.
- Existing `ui/games_view.rs:110-123` derives Optimized from any nonempty launch
  options, which is not proof of measured improvement. Existing card Edit actions
  open the editor (`:145-155`, `:229-239`), not Steam.
- Existing `ui/games_view.rs:280-348` renders all discovered games without search,
  filter, sort or view selectors. `ui/state.rs:23` sorts case-insensitive A-Z.
- Existing `models.rs:4-19` has last_played/playtime and DLSS metadata, no verified
  FPS uplift field. Performance has separate recorded metrics, not card estimates.
- Existing `ui/app.rs:23-30` has no Optimizer route; optimization already exists in
  per-game editor `game_edit_view.rs:692`, so a separate destination needs a product
  decision and must not duplicate or invent an unspecified workflow.
- Existing root DESIGN.md specifies both themes, theme-owned fonts/colors, rounded
  cards and preserved editor states; these visual rules need an explicit reference
  update during execution, not an unreviewed overwrite now.
- `.omo/plans/protonbuddy-alpha-0-1.md` retains broader native upscaling/basic
  benchmarks and real library/settings work; excludes automatic launch, rich chart
  expansion, new backends and CLI product. Its implementation is not complete.
- `git status --short` at bootstrap shows numerous pre-existing core/UI/test edits,
  untracked DESIGN.md/plans and deleted task logs. Preserve all.
- First bounded prior-session query for design-01 found this session only; recalled
  alpha scope was verified by reading the actual memory note and current alpha plan.

## Decisions (with rationale)

- intent: clear. Supplied design defines the desired visual outcome.
- review_required: true, default-on; native plan-consultant and plan-reviewer only
  after explicit plan-writing approval.
- Session tier LIGHT: planning artifacts only. Future implementation tier must be
  assessed independently; it is not assumed LIGHT.
- Do not add features inferred from reference mock content without owner selection.
- Independent read-only exploration lanes: reference `st_01a158e9` (completed),
  current app `st_01a158ea`, architecture advisory `st_01a158eb`, detail advisory
  `st_01a158ec`. Lead verifies findings and owns artifacts. No implementers.

### Advisory integration

- Architect `st_01a158eb` completed read-only: use in-place styling, preserving
  existing entities, listeners and shared command ownership. No new framework or
  duplicate editor state. This matches the lead's checked AppView/GamesView code.
- Library filters, if selected, are view-owned derived state, not discovery or
  persisted configuration. Counts are recomputed from actual games.
- Existing Optimized means only nonempty launch options. Filtering must expose
  that meaning truthfully rather than promising measured improvement; proposed
  labels are Configured / Needs setup unless the owner requests the reference
  wording with an explicit explanation.
- Reference text mentioning clocks/live telemetry supplies style examples, not
  a specified hardware-control screen. Such controls remain excluded unless
  explicitly requested; reported-VRAM hint remains its existing separate feature.
- Alpha functional dependency remains task 2 -> task 3 -> tasks 4/5/6. Serialize
  visual work on app/state/editor/performance files with that work; do not run
  conflicting queues concurrently or overwrite unaccepted worktree deliveries.
- Owner selected Launch + filters, overriding the advisory recommendation to
  defer launch. This authorizes planning that behavior, not implementation.
- Detail advisor `st_01a158ec` completed read-only. Preserve distinct discovery,
  cached-refresh failure, empty-library, missing-cover, download, pending-save,
  installed, unknown-setting and unsupported-hardware states. Mouse-only card
  interaction is insufficient accessibility QA; verify keyboard activation/focus,
  dialogs and reachable actions at 800x600 and the normal desktop size.
- Detail advisor independently reported that reference filter clicks throw because
  applyFilters reads the absent searchInput.value. Lead has read that exact source
  (`code.html:112-123`), but has not replayed the advisor's DOM probe; record it as
  advisor evidence, not a lead-run application test.
- All four research children are terminal. No product builds, tests, application
  sessions or browser reconstructions were run.
- Out-of-scope source concern, not reproduced: performance_view.rs load completion
  may overwrite a newer game selection. Alpha plan already addresses stale
  completion. Do not claim this as a proven design regression or silently add a
  concurrency refactor to the visual plan.

## Scope IN

- Faithful native visual adoption and preservation of existing workflows.
- Explicit selected-feature now/later ledger, exact implementation dependencies,
  file scopes, acceptance, native GUI scenarios and bounded checks.

## Scope OUT (Must NOT have)

- No product edits or implementation agents in this planning session.
- No Tauri/webview/React migration, external image hotlinks or static demo metrics.
- No rewriting concurrent alpha work, CLI revival, packaging changes or unrelated
  architecture cleanup.
- No new functional scope until the owner chooses it.

## Open questions

1. No feature/theme forks remain. Confirm the approach, local font-asset inclusion
   and bounded tests-after/native-GUI strategy in the explicit approval brief.

### Owner decisions - authoritative

| Choice | Resolution | Reply classification |
| --- | --- | --- |
| New features now | Direct Steam Launch and optimization/configuration-status filters with real counts | RESOLVED: selected Launch + filters |
| Deferred visible additions | Measured FPS-uplift badges and standalone Optimizer destination | RESOLVED: selected preset excludes these |
| Excluded script-only ideas | Search, alternate sorting, grid/list and Proton-GE filtering | RESOLVED: not part of selected preset |
| Theme support | Keep both: reference-matched dark and a readable light counterpart, with persisted preference | RESOLVED: owner replied Keep both |

Launch must be an explicit click/keyboard action on one installed Steam game's
card, separate from Configure; never automatic, never Save-then-launch, never
shell interpolation or direct arbitrary executable paths. Keep actual game launch
authority with Steam. This does not change the alpha prohibition on automatic
launch or add new storefronts.

Plan the system Steam URI handoff, not a game process manager: validate an app ID
as a nonzero u32 and build `steam://rungameid/<canonical-id>`. Launch uses the
user's default/current Steam client; it does not impersonate a selected account or
change another Steam root. Expose Configure separately and prevent event bubbling
from either action. A dispatched request is not proof that a game started.

Filter contract to present in the brief: All / Configured / Needs setup with
calculated counts. Configured means nonempty saved Steam launch options, not
measured performance success; explain the meaning in nearby help. Keep status
badge vocabulary consistent. No fake FPS overlays, hardcoded counts or separate
Optimizer rail item.

Both themes share geometry/typography/control states. Dark uses the rendered
reference palette; light maps the same semantic roles to readable surfaces and
text without neon-on-white contrast failures. No forced theme reset on restart.

### Font asset proposal for approval

The reference fonts are not installed on this host (`fc-match` resolved both to
Noto). Include local, licensed font assets rather than depend on system fonts or
Google/CDN requests at runtime. Proposed pins verified through upstream release
APIs: JetBrains Mono v2.304 (`cd5227bd1f61dff3bbd6c814ceaf7ffd95e947d9`)
and Geist v1.8.1 (`e1f671c727f6de7e97c1e1d26dbb44f349c19459`).
JetBrains `OFL.txt` and Geist `OFL.txt`/`LICENSE.txt` were read at the pinned
commits and identify SIL Open Font License 1.1. Ship the corresponding notices.
This introduces font data only, no Rust crate or service.

## Approval gate
status: approved
<!-- When exploration is exhausted and unknowns are answered, set status: awaiting-approval. -->
<!-- That durable record is the loop guard: on a later turn read it and resume at the gate instead of re-running exploration. -->

Approach: native in-place visual translation in five components: tokens/fonts and
both themes; rail/headers; responsive card grid; selected Launch/filter behavior;
visual continuity across existing editor/upscaling/performance/library/settings.
Use screenshot/HTML geometry at 1280px with a 256px rail, compact 200px rail,
16px gutters and responsive cards. Preserve meaningful metadata and existing
loading/error/unknown states; no mock gains, new Optimizer route or script-only
features. Filters use truthful Configured/Needs setup labels.

Dependency policy: do not replace or concurrently edit the alpha integration
queue. Theme/reference documentation and static assets can be prepared
independently; serialize shared UI changes after their alpha owner completes the
corresponding integration. No new core lifecycle, backend, packaging or CLI work.

Verification strategy for approval: bounded tests-after, regressions for filter
partition/counts, invalid app IDs and independent card actions, existing relevant
Rust tests, and one native GUI reference-fidelity pass in both themes at desktop
and 800x600. Future QA must exercise the actual app and Steam handoff, not a web
reconstruction. No prose snapshot tests, excessive matrix or unrelated campaign.

After approval only: rerun scaffold without --draft-only, run mandatory native
plan-consultant, fill the plan, run native plan-reviewer (fresh rounds, default
cap five; approval with notes counts), validate structure and deliver. Approval
does not authorize execution. If not approved, retain this gate and write no plan.

Owner receipt: answered `Approval: Approve (Recommended)` on 2026-10-20.
Review remains required. Approved scope and proposed test strategy are binding;
no implementation begins in this session.

### Execution environment receipt

Planner preflight `computer({action:"capabilities"})` on this Wayland host returned
capture=false, displayCount=0, capturePermission=prompt-or-granted,
inputPermission=prompt-or-granted, axPermission=granted and
stopReason=portal-global-shortcuts-unavailable. This is not successful native QA.
`computer({action:"close"})` returned Closed the desktop session.

Correction: the initial Bun shell `command -v` probes were invalid, not proof of
missing tools. Captured stderr is `bun: command not found: command` (exit 1).
`Bun.which` then verified cargo, dbus-monitor, busctl, xdotool, steam, xdg-open and
python3; wmctrl is absent. Do not carry the initial absence claim forward.

The plan must require native capture/input preflight at execution, record this
known setup prerequisite, and never replace GUI proof with unit tests or a browser
clone. It must not install desktop tools, alter protocol handlers, request desktop
permissions, or launch the app in this planning session. A future missing OS
permission is setup to resolve before GUI validation, not permission to waive QA.

### Plan-consultant result

Native plan-consultant `st_01a15905` completed with no remaining owner question.
Integrated: fixed four-game filter fixture/counts, canonical/invalid URI cases,
action isolation, native request-vs-startup boundary, capture prerequisite and
bounded retained-state checks. No implementation or GUI validation was performed.

Seven implementation tasks and F1-F4 now occupy the scaffolded plan; the human
summary was filled after the detailed tasks. Execution is HEAVY; this planning
session remains LIGHT. Pending: structural self-check and digest-bound native
plan-reviewer review. No plan approval claim yet.

### Review round 1 - ready

- Structural check PASS: seven implementation rows, four final-verifier rows,
  correct template order, all nested task/category/QA/commit fields, no placeholders.
- Exact canonical plan validated through root/.omo/plans/final descriptor-relative
  O_NOFOLLOW opens; directory/regular-file fstat checks; 44,911 bytes hashed from
  that final descriptor.
- Bound digest: `d36e59d2bfe6bd261f944e23358be3aaff1606800bf14c2b8a319a76b7fa6372`.
- Round: `design-01-round-1-a121ab59-d07d-4c2f-9b30-91a3e5de1ae5`.
- Convergence ledger: no findings yet; no approval before the native receipt.

Launch receipt: native plan-reviewer `st_01a15916`, launch
`071ebd4d-a1a4-4d94-8e5a-a0a9a25118d2`, round and digest above.
Only this matching terminal result may complete the lane; do not edit the plan
while this review is in flight. No replacement or polling while it runs.

### Review round 1 - approved

Matching native reviewer `st_01a15916` returned **OKAY**: no blocking contradictions;
references and pinned fonts valid; tasks actionable; all ideal-state rows mapped.
Alpha integration, native capture and launch observation are explicit execution
prerequisites, not claimed completed behavior.

Parent completion checks PASS: canonical workspace/target, persisted round/
launch/session receipt identity and descriptor-safe live digest
`d36e59d2bfe6bd261f944e23358be3aaff1606800bf14c2b8a319a76b7fa6372`
match the approved bytes. Round count 1; accepted blockers none; nonblocking
conditions are the already-recorded execution prerequisites. No re-review needed.

### Final planning evidence and teardown

- Reference inventory and owner now/later/theme/approach choices are complete.
- Structural validation PASS: seven implementation tasks, four final verifiers,
  required references/acceptance/QA/commit/category fields and template order.
- Required native plan-reviewer approval and unchanged live-plan digest PASS.
- All six read-only advisory/gap/reviewer children are terminal; research watches
  ended. Desktop capability probe was closed; no product app/browser/server/port
  was started by this planner.
- Owned `/tmp/tmp.yU7omMdJ0d`, including Bun/Node/opencode caches, removed through
  native filesystem teardown; `lstat` read-back ENOENT. Durable notepad preserved
  under `.omo/drafts/design-01-adoption-notepad.md`. No shared cache/worktree wiped.
- No Rust files changed. Rust checks and native behavior scenarios are future
  executor work, not unrun checks disguised as current evidence.
