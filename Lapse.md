# Lapse — Complete Project Documentation

**Version:** 0.3 · Cross-platform draft  
**Product name:** Lapse (selected name; availability not verified)  
**Platform strategy:** Windows and macOS are equal MVP targets; Linux is outside initial scope  
**Status:** Concept / pre-development; not implemented.

> Set it. Forget it.
>
> Choose where your files go. Choose how long they stay.

This single document is the source of truth for the product vision, interface, requirements, architecture, safety policy, QA, and development roadmap. It supersedes the three earlier draft documents under the previous product name.

## Contents

- Part 1 — Project overview
- Part 2 — Product requirements
- Part 3 — Engineering and safety specification

## Part 1 — Project overview

### The idea

- Keep for a day, a week, a month, 90 days, a custom duration, or forever.
- Review upcoming expirations and extend, cancel or protect files anytime.
- At expiration, eligible approved files move to macOS Trash or Windows Recycle Bin, never permanently deleted by Lapse. Throughout this spec, “Trash” means the platform’s recoverable removal mechanism; interface labels must use the appropriate OS term.
- Everything essential happens locally, without an AI API or account.

### Planned experience

1. Download a file.
2. Select its lifespan in a compact Lapse prompt.
3. Get a reminder before expiration.
4. Lapse safely moves the file to Trash if identity, permissions, and policy still allow it.

If you dismiss a prompt, nothing is scheduled.

### MVP

Cross-platform menu-bar (macOS) and system-tray (Windows) utility with authorized folder monitoring, manual file selection, persistent schedules, reminders, pause, protection, history and safe Trash / Recycle Bin handling. Browser-assisted download-time selection is a gated milestone for both platforms after the safety foundation. Integration into every app's Save As dialog is not supported by ordinary third-party APIs.

### Project status

No installation command, verified browser support list, executable, or license has been finalized. This specification describes planned functionality, not existing features.

---

## Part 2 — Product requirements

### 2.1 Product vision

Lapse is a local-first file lifecycle utility that makes temporary files expire automatically. It should feel like a missing operating system feature, not another file manager. Users decide how long they need a file when they download it, save it through an integrated workflow, or select an existing file. Lapse handles the rest, with reminders, safe removal, and recovery.

**Core principle:** prevent clutter at the point of creation rather than asking people to clean up later.

**Positioning:** Lapse is not an AI assistant, cloud storage service, duplicate finder, or aggressive system cleaner. It is a narrow, trustworthy file-lifespan layer.

### 2.2 Problem and audience

Downloads, screenshots, installers, archives, temporary exports, and one-off attachments accumulate because deleting them later requires remembering why they were saved. Existing cleanup rules can be useful but may be too broad or require configuration. Lapse captures the user's intent for individual files at the right moment.

| Audience | Typical job |
|---|---|
| Everyday computer users | Keep Downloads tidy without regular cleanup |
| Students | Retain assignment references or temporary worksheets for a defined period |
| Designers and creators | Expire temporary export files, reference images and ZIPs |
| Developers | Expire installers, test artifacts and disposable downloads |

**Job to be done:** When I save a file I only need temporarily, let me choose its lifespan immediately so I don't need to remember to remove it later.

**Hypotheses to validate:** people will choose an expiration often enough to reduce clutter; download-time placement is more convenient than a separate cleaning app; recoverable Trash behavior and explicit consent establish trust.

### 2.3 Experience principles

- Native-feeling, quiet, fast, and respectful of focus.
- No account or network service required for core functionality.
- Never automatically expire a file merely because it exists in Downloads.
- No permanent deletion in the MVP; expiration moves eligible files to system Trash.
- Never guess when identity, permission, or safety is uncertain.
- Keep files forever by default until the user explicitly schedules them or opts into an eligible rule.
- The system Trash can be emptied independently; recovery is not guaranteed forever.
- Distinguish scheduled removal from actual freed storage. Moving a file to Trash does not necessarily release disk space.

### 2.4 Core workflows

#### A. Preferred experience: choose a lifespan while saving
The North Star is a save experience that combines filename, location, and retention choice.

```text
Save file
Name:         Project-assets.zip
Where:        Downloads
Keep for:     [ Never expire ▼ ]
              1 day · 7 days · 30 days · 90 days · Custom
              Expires: Jan 23, 2027, 10:00 AM
              Moves to Trash when due.
                [ Cancel ] [ Save ]
```

This is a conceptual Lapse-owned save experience, not a claim that the application can insert UI into every system dialog. For supported browser flows, begin with a separate, compact Lapse prompt during or just after downloading. For an owned download flow, use a native save panel with an accessory control; the transfer must finish successfully before a schedule becomes active. The regular download/save path must remain usable when Lapse is unavailable.

#### B. MVP: choose after a download
1. With explicit permission, Lapse watches a user-selected local folder.
2. It identifies a likely new, completed download and presents a compact, non-blocking prompt or pending item.
3. User selects a duration or Never expire. Dismissing/ignoring the prompt leaves the file unscheduled.
4. Lapse verifies the file and records the exact deadline.
5. A reminder appears before expiry; the user can extend, protect, or review.
6. When due and safe, the file moves to system Trash and a history event appears.

Multiple arrivals are grouped; do not interrupt the user for every file. Do not infer completion from a single filesystem event.

#### C. Existing files
Select one or more eligible files using an in-app native file picker or drag and drop. Set a lifespan, preview the affected files, and confirm. Optional Finder and Windows File Explorer context actions in a later milestone reduce friction.

#### D. Change or cancel
From the menu bar, the upcoming-expirations list, or an alert, users can extend the deadline, choose a new date, or select Never expire. Never expire cancels any existing deadline and overrides any future opt-in rule for the tracked identity until the user explicitly changes that protection.

#### E. Expire and recover
When the deadline arrives, the background scheduler revalidates the identity, scope, and protection state. It moves only eligible files into Trash. Show the operation result. Offer recovery when the actual trashed item remains accessible and identifiable; otherwise provide a clear instruction to review system Trash. Restoration never overwrites a file and removes the expiration unless the user schedules it again.

### 2.5 Information architecture and interface

| Surface | Contents |
|---|---|
| Menu bar / system tray | Upcoming count; next expirations; Add file; Pause automation; Open Lapse |
| Inbox | Recently detected files awaiting a retention decision |
| Scheduled | File, location, expiration date, status, actions; sort by due date |
| Expiring soon | Group deadlines and offer Extend or Never expire |
| Protected | Explicit Never expire records; remove protection only on request |
| History | Trashed, restored, cancelled, deferred, failed and externally missing events |
| Settings | Watched folders, login behavior, reminders, pause, privacy, diagnostics |

#### Design language
Use platform-standard controls where possible, system typography, neutral surfaces, restrained accent color, comfortable spacing, and subtle translucency where it improves context. Favor small utility windows over a large dashboard. Avoid ornamental metrics or animations that obscure the action. Use natural spring-like feedback only for supported interactive elements; honor OS reduced-motion and contrast settings, VoiceOver on macOS, Narrator and high contrast on Windows, and keyboard navigation. Use OS terminology, title-bar conventions, keyboard shortcuts and system typography rather than mimicking macOS controls on Windows. Avoid copying the appearance of another app exactly.

#### Suggested microcopy
| Context | Copy |
|---|---|
| First-run title | Keep what matters. Let the rest go. |
| Download prompt | How long do you need this file? |
| Duration control | Keep for |
| Permanent retention | Never expire |
| Confirmation | Scheduled to move to Trash on [date and time]. |
| Reminder | This file expires tomorrow. Keep it longer? |
| Success | Moved to Trash. |
| Uncertain identity | This file changed. Review it before removal. |
| Permission issue | Lapse needs access to this file. Nothing was removed. |
| Pause | Automatic expiration is paused. |

### 2.6 Requirements and scope

| ID | Requirement | Priority |
|---|---|---|
| P01 | User-granted folder access and file selection | Must |
| P02 | 1, 7, 30, 90-day presets, custom date/time, Never expire | Must |
| P03 | Per-file explicit scheduling and cancellation | Must |
| P04 | Download detection with completion safeguards and pending inbox | Must |
| P05 | Durable schedule and expiration after sleep/restart, without duplicates | Must |
| P06 | Advance reminder, extend, protect, pause | Must |
| P07 | Revalidate file identity and use recoverable Trash only | Must |
| P08 | History, actionable errors, recovery where possible | Must |
| P09 | Local-only preferences and schedule storage | Must |
| P10 | Multi-file selection and batch schedule preview | Should |
| P11 | Browser extension with native companion, scoped permissions | Next |
| P12 | Finder and File Explorer integration for supported context actions | Next |
| P13 | User-approved rules with precedence, dry run and exclusions | Later |
| P14 | Lapse-owned download/save workflow with retention picker | Later, subject to integration spike |
| P15 | Both macOS and Windows support, independently validated platform adapters and signed installers | Must |

**Out of scope for MVP:** arbitrary system Save As modifications, permanent deletion, recursive folder deletion, cross-device syncing, AI suggestions, administrator or full-disk access, automatic age-based deletion of existing files, cloud-synced folders, network shares, removable drives, system folders, and Linux support.

#### Time semantics
A preset day is a 24-hour duration from the recorded scheduling instant after confirmed file completion. A custom date uses the user's local timezone when chosen and is stored as an absolute time. Show an exact date and time in confirmations. Device sleep or offline time does not extend the deadline automatically; missed deadlines enter a reviewable grace period, not a burst of unattended removals.

### 2.7 MVP success criteria

- Core flows pass the same acceptance tests on both Windows and macOS. No platform may silently omit protection, reminders, pause, or safe removal.
- A new user can grant folder access and schedule a file without documentation.
- User can choose, modify, cancel, or pause any schedule before execution.
- A download that is incomplete, missing, replaced, or not permitted is never removed.
- No unapproved file moves, no permanent deletes, and no deletion based on a filename alone in release-blocking tests.
- Standard flows work offline and persist through restart.
- Clear evidence of what happened to every scheduled file.

#### Validation plan
Test a clickable prototype with everyday users, students, developers and creators. Compare the post-download prompt, a pending inbox, and a browser-assisted prompt. Observe completion rate, friction, prompt dismissal, perceived trust, and whether users actually schedule files. Track time-to-schedule, percentage of opted-in files, cancellation/extension, expired items moved to Trash, prevented unsafe actions, and recovery outcomes locally with consent. Do not treat trashed bytes as freed space or claim measured demand before testing.

### 2.8 Roadmap and release gates

1. **Prototype:** native-feeling download prompt, schedule list, expiration editor; dummy files only.
2. **Safety alpha:** file identity model, scheduling, fake clock, Trash adapter, recovery and crash tests; use an opt-in temporary test directory.
3. **MVP beta:** folder monitor, inbox, persistent scheduler, menu bar / tray, notifications, onboarding, pause and history on both operating systems; limited supported locations.
4. **Browser pilot:** one Chromium browser on both operating systems; verify download lifecycle events, final path, native messaging and permission behavior. Do not block downloads if the companion is unavailable.
5. **Native convenience:** evaluate Finder / Explorer context integration and owned save-panel workflows. Expand only after the risk model passes.
6. **General availability:** release signed macOS and Windows packages after identical core acceptance scenarios plus platform-specific safety tests pass. If one platform fails a release gate, keep that build in beta rather than claim parity.

**Release gate:** safety-critical tests pass on real supported macOS and Windows versions, signed distribution and permissions validated on both, and no unresolved known wrong-file-removal defect.

### 2.9 Distribution and business model

Start with a small signed beta for both Windows and macOS. Prefer direct distribution initially: notarized macOS DMG and signed Windows per-user installer. Evaluate Mac App Store and Microsoft Store restrictions before pursuing either. Do not require administrator access to run. Distinguish offline core use from installer prerequisites (e.g. WebView2). Offer transparent permissions and an easy uninstall that stops scheduling. Consider free manual scheduling plus a one-time paid automation tier only after user feedback; core safety and recovery should never be paywalled.

### 2.10 Open decisions

Brand availability and trademark review; minimum supported macOS and Windows versions, CPU architectures; distribution channel; supported folders; reminder defaults; whether browser integration is necessary for launch; pricing and license. These are proposals, not committed requirements.

See Part 3 below for architecture, security constraints, acceptance tests and integration references.

---

## Part 3 — Engineering and safety specification

### 3.1 Technical objectives

Implement a lightweight local file-lifecycle service that manages user-approved retention schedules, persists across app restarts and sleep, safely identifies the intended file, and moves it to system Trash only when appropriate. Treat safety as more important than punctual expiration.

**Launch targets:** Windows and macOS with a shared Rust core and Tauri 2 desktop shell, React + TypeScript frontend. Proposed initial test baseline: Windows 11 x64 on NTFS, macOS 14 or later on APFS (Apple Silicon and Intel where supported). Assess support for Windows ARM64, Windows 10 and older macOS separately; never advertise a version or CPU architecture without passing the release gate. Use native bridges only where required; Swift/Objective-C are optional macOS integration languages, not the domain language. Linux may reuse the core later but is not promised.

Pin stable Rust, Node and package-manager tooling and audit dependency versions before implementation. Rust memory safety is not filesystem transactional safety.

### 3.2 System architecture

```text
        Tauri 2 client (React / TypeScript)
      menu bar / tray · inbox · settings · history
                       |
           authenticated local interface
                       |
         Lifecycle coordinator / scheduler
                |       |        |
          SQLite store  |    reminders
                       |
         Identity validator + permission gate
                       |
                OS adapter: Trash / Recycle Bin

  User-selected folder monitor ------------> coordinator
  Optional browser extension -> native bridge -> coordinator
  Optional Finder / Explorer integration --------------> coordinator
```

Use one authoritative writer for schedules and file actions; UI, extensions and observers request operations through it. An interprocess service is only justified when needed. Start with a tray / menu-bar app that continues running when its main window closes. Pilot a supported login/background mechanism after explicit opt-in. If background execution is disabled, disclose that expiry processing requires Lapse to run.

| Component | Candidate technology / responsibility |
|---|---|
| UI | Tauri 2, React, TypeScript, Tailwind CSS; optional Motion for restrained animations |
| Domain | Rust structs/enums, policy engine, injectable clock, testable traits |
| Persistence | SQLite via rusqlite; transactional migrations, durable jobs, unique IDs |
| Folder observation | notify crate; FSEvents on macOS, ReadDirectoryChangesW on Windows; debounce and reconcile [6] |
| File access | Native pickers; explicit scoped grants; macOS bookmarks when required, Windows ACL-aware access |
| Identity | Native volume and file IDs, independently checked metadata and permitted path |
| Scheduler | Tokio or equivalent async runtime; next-due timer; wake, startup and periodic reconciliation |
| Notifications | Platform notification adapter (Tauri plugin or native bridge); consent and quiet mode |
| Login | User-consented Tauri autostart or supported platform registration; no privileged service |
| Time and serialization | chrono, serde; UTC deadlines and versioned data |
| Safe removal | OS-native Trash / Recycle Bin adapter; evaluate trash crate only if its behavior satisfies strict safety gates |
| Browser pilot | Chromium WebExtensions downloads events + Native Messaging on both OSes |
| Context integration | Evaluate supported Finder actions and File Explorer commands, limited to opted-in locations |

#### Platform adapter matrix

| Capability | macOS | Windows |
|---|---|---|
| File identity | APFS volume/file resource IDs; bookmark resolution as applicable [4] | NTFS file handle, GetFileInformationByHandleEx / FileIdInfo (128-bit ID + volume serial) [7] |
| Filesystem events | FSEvents / notify | ReadDirectoryChangesW / notify |
| Safe removal | Foundation FileManager.trashItem [3] | Shell IFileOperation with explicit FOFX_RECYCLEONDELETE intent [8]; verify recoverable outcome, abort if uncertain |
| Permission boundary | App-granted directory, OS privacy rules, bookmarks where sandboxed | App-approved directories plus ACL and access checks; no UAC elevation |
| Scope safety | Reject symlinks, aliases, packages and unsupported volumes | Reject reparse points, junctions, symlinks, alternate data streams, device paths, cloud placeholders and unsupported volumes |
| Launch and UI | Menu-bar icon; opt-in login; WKWebView; native panels if needed | Notification-area icon; opt-in sign-in launch; WebView2; native file dialogs |
| Integration | Finder actions; owned NSSavePanel | Explorer actions; owned IFileSaveDialog or companion window |
| Packaging | Developer ID signed/notarized .app / .dmg [10] | Authenticode signed per-user .exe installer (NSIS); evaluate MSI; handle WebView2 prerequisite [9] |

MVP should default to explicitly authorized, verified local APFS/NTFS directories only. Windows Known Folders may be redirected or backed by OneDrive; detect actual location and exclude unsupported cloud/sync, UNC and remote targets. Do not infer scope from a string prefix; use component-aware validation, resolve the directory identity and verify containment on every operation. Tests must cover normalization, case sensitivity, hard links, case-insensitive aliases, and native path encoding. If a reference cannot be safely re-resolved, pause and ask for review. Do not assume stable IDs across all filesystems or across deletion/reuse.

#### Frontend / IPC boundary

Keep all destructive decisions in the Rust coordinator. Bundle local UI assets; no remote web content in privileged webviews. Explicitly scope Tauri v2 capabilities by surface, restrict command permissions, use a restrictive CSP and expose only necessary lifecycle commands [11]. Do not expose generic shell, filesystem write/delete or unrestricted path APIs to JavaScript. Frontend cannot bypass permission or identity checks. Do not assume that the Tauri or trash crate abstracts away platform safety differences.


No elevated helper, shell command deletion, permanent deletion fallback, root privileges, unrestricted folder access or external service in MVP.

### 3.3 Integration strategy

#### MVP: post-download detection
Observe only user-approved local folders. File events are hints; rescan within granted scope and correlate changes. Ignore existing files at first launch, hidden files, directories, packages, aliases, symlinks, common partial-download names and unrecognized candidates. The first supported integration should prefer a proven completion event when available. For generic folder observation, use a stability window (e.g. repeated size/mtime checks) merely to identify candidates, never as proof of write completion; require user confirmation that the file is complete before scheduling. Recheck before execution. If confidence is insufficient, leave pending or untracked. Group notifications and cap queue size.

#### Browser pilot
Use a minimal extension with downloads and nativeMessaging permissions only as needed. Ask the user about retention via a browser extension UI or companion prompt, ideally while a supported workflow is initiated. Standard browser save dialog remains unchanged. Correlate browser/profile and download ID, wait for the actual completed download event and retrieve the final filename; validate independently in the native app, obtain authorized location and file identity, and only then activate the schedule.

Do not hold filename determination indefinitely to wait for user input or attempt arbitrary absolute save paths through extension suggestions. An ordinary download must succeed when Lapse is absent, the user cancels the prompt, or messaging fails. The bridge must reject any untrusted pathname, unexpected origin, arbitrary command, or direct delete request. User decisions live in trusted extension or native UI, never webpage content. Do not retain source URLs or browsing history by default.

#### Native Save As
AppKit’s NSSavePanel accessoryView can add controls to an app-owned save dialog, not arbitrary third-party dialogs [1]. On Windows, evaluate IFileSaveDialog customization for an owned dialog, or use a separate companion prompt. Consider a Lapse-owned download or import workflow later. A save decision is provisional until the new file actually exists, has completed, and has been verified. Do not intercept or modify other applications' UI with unsupported injection.

#### Cross-platform
Define Rust traits for FileIdentity, ScopeValidator, Watcher, RecoverableRemoval, Notifications, StartupRegistration and Clock. Compile the relevant implementation using platform cfgs. Feature-detect supported integrations and retain core behavior when optional integrations are absent. Build native binaries for each supported architecture; cross-platform means shared source, not one executable that runs on every OS.

### 3.4 Data model

Proposed schema, not production migrations.

| Table | Fields |
|---|---|
| files | id UUID, display_name, last_known_path, platform_reference_blob (bookmark on macOS where applicable, verified handle-derived identity data on Windows), volume_id, resource_id, identity_generation / metadata snapshot, scope_id, size_bytes, modified_at, created_at, state, protected, revision |
| schedules | id UUID, file_id, expires_at_utc, timezone_at_selection, duration_kind, source, reminder_due_at, reminded_at, state, grace_until, revision |
| scopes | id, platform-specific authorized_directory_reference, display_path, enabled, created_at |
| events | id, file_id, schedule_id, operation_id UNIQUE, type, reason_code, occurred_at_utc, optional verified_trash_reference, result |
| settings | key, value, revision |

A file record is not its path: paths can be reused. Resource identifiers are treated as opaque, volume-scoped where supported, not assumed globally persistent; verify semantics per filesystem and across restart. Store only metadata necessary to manage the lifecycle; do not read/upload file contents for analytics. If identifiers cannot be reliably reconstructed, require review. SQLite constraints should enforce at most one active schedule per file, and no active schedule while explicitly protected. Keep records/revisions and events durable before reporting success. Restrict store and IPC access to the current user.

#### State machine
```text
detected -> pending -> scheduled -> expiring_soon -> due
                 |           |                |
                 -> ignored  -> protected     -> deferred / review_required
                             -> cancelled    -> moving_to_trash
                                              -> trashed
                                              -> failed
trashed -> restored (unscheduled)
any pre-removal state -> missing / review_required
```

State transitions are guarded by expected revision. Never expire overrides any active deadline, including one waiting to execute. A completed action cannot be retroactively cancelled; show its result and recovery option. Restoring clears the schedule.

### 3.5 Safety policy — release blocking

#### Eligible targets
MVP accepts individually identified regular local files in explicitly authorized, supported user directories only. Exclude directories, packages, symbolic links, aliases, hard-linked files unless explicitly and safely supported, system/app locations, cloud-managed paths, network/remote folders, removable media and files already in Trash. Reject paths escaping authorized scope through path components or symlink traversal. Do not grant access to broad system roots. Reject unsupported filesystem/identity operations fail-closed.

#### Identity checks
At scheduling, capture a persistent reference plus independent resource identity and volume identity using supported APIs, along with observations such as size and modification time. At removal, resolve and verify all available identity and scope checks. Identity changes, stale bookmarks, moved-outside-scope items, ambiguous rename/move, replacement, or meaningful content modifications mean review, not removal. Renames within scope may follow the file only if identity and authorization are independently verified. Copies are distinct files and never inherit schedules automatically. Security-scoped bookmarks may help preserve granted access [4], but they are not sole proof of identity or authorization; helper entitlements and signing behavior must be tested. Windows volume serial and handle-derived FileIdInfo [7] must be compared independently from the path and metadata. File IDs can be reused; an uncertain generation or stale reference requires review.

#### Race conditions
Serialize all schedule updates, protections and removal claims. Revalidate immediately before the destructive filesystem operation. Investigate filesystem-level TOCTOU defenses and supported file coordination; path-based Trash APIs alone do not guarantee race-free identity binding. If the supported platform adapter cannot establish sufficiently safe execution in an adversarial or changing location, disable automatic removal for that case and require review. The app must not claim an absolute zero-risk guarantee.

#### Expiration policy
1. Read current record and revision in authoritative coordinator; check pause and protection.
2. Resolve reference, access permissions and current file identity.
3. Recheck expected metadata and supported location; verify not incomplete or detectably in use. A reliable universal open-file detector is not assumed; uncertain/modified files defer.
4. If reminder could not be delivered or deadline was missed during downtime, apply safe grace/review policy; never mass-trash on startup.
5. Persist an operation intent with unique ID before invoking Trash. Recheck revision and identity under serialized execution; invoke only the validated recoverable OS operation [3, 8]. On Windows, do not assume undo flags alone guarantee recycling; require supported recycle behavior and tested failure handling. If the Recycle Bin cannot accept the item, is disabled, size-policy prevents recycling, or the outcome cannot be assured, do not invoke an irreversible operation. Never use DeleteFile, unlink, remove_file, permanent-delete fallbacks or auto-confirm any permanent deletion prompt.
6. Persist actual outcome and verified resulting reference. On failure, record error and leave file alone; no unlink/remove fallback.
7. Notify on success as permitted. If a process crashes mid-move and outcome is ambiguous, reconcile conservatively; do not retry against a reused filename.

#### Recovery
Offer Restore where the verified trashed item is accessible. Use the original location only if still authorized; if occupied, require new destination or allow system recovery, never overwrite. Revalidate actual trashed identity. When no safe programmatic recovery exists, explain that the user can review Trash. The OS or user may already have emptied it.

### 3.6 Scheduler behavior

Store absolute UTC deadlines, preserve the timezone selected for display, use an injectable clock for tests, and recompute after clock changes, app restart or wake. Preset days are fixed 24-hour intervals. Custom dates resolve at selection; reject invalid or past times and clarify daylight-saving ambiguity.

Proposed defaults:
- Reminder 24 hours before expiration; for shorter durations, prompt earlier when practical.
- If reminder permission is denied or delivery cannot be reasonably established, surface the item as due for review rather than silently moving it.
- On missed deadlines, show the due items and allow at least 24 hours to review after reconciliation; require a fresh user confirmation for ambiguous or large batches.
- Pause is durable. Resume previews overdue schedules and grace/review status.
- Use bounded, backoff-based retries only for clearly transient non-destructive checks. Avoid repeated prompts and high-frequency rescans.

The exact grace/reminder policy is a beta usability decision; safety defaults remain conservative.

### 3.7 Local interface contract

Versioned illustrative commands, not a public network API:
- detectCandidate(scopeID, observationID, proposedReference)
- schedule(fileID, retentionChoice, expectedRevision, idempotencyKey)
- protect(fileID, expectedRevision)
- extend(fileID, newDeadline, expectedRevision)
- cancel(fileID, expectedRevision)
- listPending / listSchedules / listHistory
- pause / resume
- restore(historyEventID, approvedDestination)

Return structured results: accepted, duplicate, invalid, not_authorized, stale_revision, protected, review_required, failed. No external command can request direct arbitrary path deletion. Enforce limits, schema checks, authentication/authorization and transport-specific caller checks at entry. Native messaging host must restrict allowed extension origins [2], validate payloads, and accept only high-level lifecycle requests. Keep logs free of paths, bookmarks, secrets and source URLs unless explicitly enabled for local diagnostics.

### 3.8 QA acceptance matrix

| ID | Scenario | Expected result |
|---|---|---|
| T01 | Schedule completed test file for 7 days | Exact deadline persisted and shown |
| T02 | Dismiss prompt or choose Never expire | No active deadline; no removal |
| T03 | Pause before deadline, restart | File remains; pause persisted |
| T04 | Extend/protect concurrently with due job | Serialized revision check; no removal if protection wins before claim |
| T05 | Rename inside authorized folder | Follow only verified identity; otherwise review |
| T06 | Replace path with unrelated file | New file untouched; review |
| T07 | Copy tracked file | Copy unaffected |
| T08 | Move outside granted scope | No removal; permission/review state |
| T09 | Symlink or parent path changed | No removal; fail closed |
| T10 | File edited after scheduling | Review; no blind removal |
| T11 | Partial or interrupted download | No schedule activation |
| T12 | Permission revoked or bookmark stale | No removal; clear recovery path |
| T13 | System Trash unavailable | No permanent fallback; error persisted |
| T14 | Restart, sleep, late wake, DST/time change | Correct deadline and grace state; no duplicate operations |
| T15 | Crash just before/after Trash API | Reconcile safely; no repeat against same pathname |
| T16 | Duplicate folder/browser events | One candidate/schedule; idempotent |
| T17 | Restore with filename collision | Never overwrite; request destination |
| T18 | Trash emptied externally | Recovery unavailable disclosed |
| T19 | Protected file matches later auto rule | Explicit protection wins |
| T20 | Untrusted extension/page message | Rejected; no filesystem side effect |
| T21 | Cloud/network/removable/system path | Unsupported; no schedule/removal |
| T22 | No companion or extension disconnect | Normal browser download continues |
| T23 | Keyboard, VoiceOver, contrast, reduce motion | All core actions accessible and readable |
| T24 | Clean uninstall / disabled login item | Scheduler stopped; unscheduled files untouched |
| T25 | Windows Recycle Bin disabled, quota exceeded, file too large, or recycle denied | No permanent removal; record deferral/error |
| T26 | Windows path aliases, junctions, alternate streams or cloud placeholders | Reject unsupported or ambiguous candidates |
| T27 | macOS stale security scope, alias or package | No removal; ask for review |
| T28 | Windows file locked or ACL changed | No elevation or forced removal; defer |
| T29 | Native OS restart/login and sleep on both targets | Scheduler state restored, no duplicate or bulk surprise removal |
| T30 | Clean signed install, upgrade, offline prerequisites and uninstall | Per-platform verified behavior; no data loss or lingering scheduler |
| T31 | Same schedule/source files on both OSes | Same core decisions; correct OS-specific Trash/Recycling text and result |
| T32 | Tauri frontend malformed IPC or arbitrary filesystem request | Rejected; no filesystem side effect |
| T33 | Windows path replaced after scheduling / macOS identity recycled | Different file untouched; require review |
| T34 | File Explorer / Finder UI, optional browser bridge unavailable | Core still works; browser downloads proceed unhindered |

Test with fake clocks and adapters first, then user-created disposable files on supported macOS and Windows versions and filesystems. Add adversarial tests for identity changes, symlink swaps, race windows, clock tampering, malformed IPC and database failures. No destructive test runs on personal documents. Track failures by severity; wrong-file removal, unrecoverable fallback, unauthorized operation and ignored protection are release blockers.

### 3.9 Implementation sequence

1. Create a Rust Cargo workspace for domain types, time policy, storage interface and fake clock; unit-test transitions.
2. Implement SQLite migration and durable jobs; test crash recovery with fake Trash adapter.
3. Spike authorized pickers, platform-specific identity, permission lifecycle and recoverable removal on APFS and NTFS using dedicated test folders; document unsupported cases.
4. Build Tauri 2 tray / menu-bar app, add-file flow, schedule list, protection, pause and history. Wire the service only after identity spike.
5. Add folder observer and pending inbox with confirmation, completion heuristics and deduplication.
6. Add optional consented notifications and login integration; test wake/restart and missed deadlines.
7. Sign both packages, test deployment/permissions on native CI runners and real devices, conduct cross-platform beta and fix release blockers.
8. Pilot Chromium extension; add supported download-time integration only after validation.

Suggested future repository structure:
```text
lapse/
  Lapse.md
  README.md
  Cargo.toml
  Cargo.lock
  crates/
    lapse-core/
    lapse-storage/
    lapse-scheduler/
    lapse-platform/       # macos.rs, windows.rs, traits
  apps/
    desktop/              # React + TypeScript + src-tauri
    browser-extension/    # optional integration pilot
    native-messaging-host/
  tests/
  .github/workflows/      # macOS and Windows CI
```

#### Cross-platform build and release checklist

- Run Rust formatting, linting, unit tests, migration tests, frontend typechecking and production builds on both macOS and Windows CI runners. Use locked dependency versions and review unsafe Rust/FFI.
- CI smoke tests must not perform destructive real-file operations outside disposable test folders. For release, repeat platform adapter tests on actual supported installations, including clean install, upgrade, restart, permission removal and uninstall.
- macOS: build per validated Intel/Apple Silicon targets or a validated universal app; sign app and native helper, notarize/staple distributed build, and test OS privacy grant behavior.
- Windows: build per validated architecture, sign binaries/installers, check WebView2 runtime installation and offline installation option, verify standard-user behavior without elevation and validate SmartScreen handling. Installer setup may require network unless prerequisites are present or bundled; this does not change local-only runtime.
- Store schedule data in OS-appropriate application-data directories. Do not use a shared network database. Preserve data across upgrades with tested migrations; uninstall stops auto-start and scheduling and asks separately before removing local records.
- Confirm Chrome/Edge integration separately per browser and OS; Windows Native Messaging registration must be per-user where supported, macOS host manifests must be in browser-supported paths; exact extension origins configured. Ensure downloads proceed normally without the companion.
- Release neither a permanent fallback path nor a platform-specific regression. Supported OS, architecture, filesystem and browser lists must reflect actual tests.

### 3.10 Primary technical references

Checked for this draft; these sources support APIs, not a guarantee that the proposed system will work as designed.

1. Apple AppKit: NSSavePanel and accessory views — https://developer.apple.com/documentation/appkit/nssavepanel and https://developer.apple.com/documentation/appkit/nssavepanel/accessoryview
2. Chrome Extensions: Downloads events and Native Messaging — https://developer.chrome.com/docs/extensions/reference/api/downloads and https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging
3. Apple Foundation: FileManager.trashItem(at:resultingItemURL:) — https://developer.apple.com/documentation/foundation/filemanager/trashitem(at:resultingitemurl:)
4. Apple Foundation: NSURL bookmarks and security scope — https://developer.apple.com/documentation/foundation/nsurl

5. Tauri 2 architecture — https://v2.tauri.app/concept/architecture/
6. notify filesystem backend support — https://docs.rs/crate/notify/latest
7. Microsoft FILE_ID_INFO — https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_id_info
8. Microsoft IFileOperation operation flags and recycle intent — https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags
9. Tauri Windows installers and WebView2 — https://v2.tauri.app/distribute/windows-installer/
10. Tauri macOS signing and notarization — https://v2.tauri.app/distribute/sign/macos/
11. Tauri capability permissions — https://v2.tauri.app/security/capabilities/

All other technology selections are proposed and must be validated in an engineering spike. Platform restrictions, extension-store policies, notarization and sandbox distribution requirements should be checked before shipping.
