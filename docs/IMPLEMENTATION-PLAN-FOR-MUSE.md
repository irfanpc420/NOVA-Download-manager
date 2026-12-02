# NOVA Download Manager — Master Implementation Plan for Muse

**Document role:** authoritative implementation handoff and release scope  
**Repository:** `irfanpc420/NOVA-Download-manager`  
**Target platforms:** Windows, Linux, macOS, Android  
**Product model:** local-first; no mandatory account or cloud service  
**Operational project owner / technical lead:** ChatGPT. **Lead engineer / implementer:** Muse. **Ultimate product and repository owner:** the human user, who retains final approval for scope and public release.

This plan supplements the product specification, architecture, technical decisions, security policy and test strategy. If documents conflict, preserve the product constraints in this plan and report the conflict before making an irreversible architectural change.

---

## 1. Mission and product outcome

Build NOVA Download Manager into a dependable, production-quality, cross-platform download manager. The product should provide the familiar capabilities users expect from a mature download manager while being honest about platform and server limitations.

The product is not complete merely because a demo UI exists or a single HTTP download works. Release readiness requires reliable transfer behavior, durable task state, safe file handling, native platform integration, accessibility, packaging, security review and evidence from automated and real-device testing.

### Product principles

1. Correctness and recoverability before headline speed.
2. Ordinary Android operation must work without root.
3. Root is optional, opt-in, least-privilege and never assumed from an `su` binary alone.
4. No mandatory account, remote backend, cloud sync or analytics in the initial product.
5. All external/browser handoff is explicit and user-triggered.
6. No DRM, paywall, authentication-wall or access-control circumvention.
7. Do not silently overwrite files or silently intercept browser traffic.
8. Never claim a capability is supported unless the implementation and platform evidence support that claim.

---

## 2. Roles, authority and source-of-truth workflow

The operating arrangement is explicit: **ChatGPT is the project's technical owner and architecture/audit lead; Muse is the lead engineer who builds the product.** The human user is the ultimate owner of the GitHub repository and retains final authority over product scope, account permissions and public release.

### ChatGPT — project owner / technical lead / independent auditor

ChatGPT is responsible for:
- Maintaining the authoritative product plan, architecture and milestone acceptance criteria.
- Reviewing Muse's baseline audit and approving the engineering sequence.
- Making and documenting technical direction decisions within the agreed product scope.
- Independently auditing every meaningful milestone: source diffs, security, correctness, data integrity, tests, platform behavior and release evidence.
- Issuing findings with severity, exact file/line references, impact and required remediation.
- Accepting, conditionally accepting or rejecting milestones; Muse must address blocking findings before moving on.
- Keeping the project status truthful and communicating decisions to the human owner.

In this workflow ChatGPT does not act as the primary coder. It must not silently take over implementation from Muse or approve work without inspecting the actual diff and evidence.

### Muse — lead engineer / primary implementer

Muse is responsible for:
- Performing the first read-only baseline audit before changing code.
- Implementing the approved architecture in coherent, reviewable increments.
- Writing and maintaining source, configuration, tests, migrations, CI and engineering documentation.
- Running formatting, lint, unit/integration tests and platform builds as appropriate.
- Creating branches/commits/PRs and reporting exact SHAs, changed files, commands, logs and limitations.
- Fixing defects identified by ChatGPT and returning the exact new commit for re-audit.

Muse must not hide failures, weaken or delete tests to obtain green CI, mark unimplemented features complete, or claim platform support without evidence. Muse must not make major architecture/scope changes without approval from ChatGPT and, where product scope or release is affected, the human owner.

### Human user — ultimate product/repository owner

The human user owns the GitHub account/repository and has final say on product priorities, scope changes, credentials, signing and public release. ChatGPT's “project owner” role means operational technical ownership and audit authority in this collaboration, not legal ownership of the user's repository or accounts.

### Required engineering/audit cycle

1. Muse audits the exact current repository commit without edits.
2. ChatGPT reviews the audit, corrects omissions and approves the baseline.
3. Muse proposes a milestone-sized implementation sequence.
4. Muse implements one coherent milestone on a branch and runs relevant checks.
5. Muse submits exact commit SHA, diff summary, commands, logs, test counts, platform evidence and remaining risks.
6. ChatGPT audits the actual diff and evidence and records findings.
7. Muse fixes blockers and returns a new SHA for re-audit.
8. A milestone advances only when ChatGPT marks it accepted or accepted with explicitly listed non-blocking notes.

The Git repository is the shared source of truth. Do not ask the human owner to manually relay code between agents when direct repository access is available. Never treat Muse's self-report as independent audit approval.

---

## 3. First task — mandatory baseline audit (no feature coding yet)

Muse must first inspect the exact current `main` commit and report:

- Exact commit SHA and branch.
- Full repository tree and module responsibilities.
- Current build/test/CI configuration and recent CI failures.
- Rust core: URL validation, redirects, HTTP status handling, streaming, cancellation, resume metadata, validators, partial-file lifecycle, atomic/no-clobber publication, retries, error types and concurrency safety.
- Desktop: Tauri commands, React state model, queue/concurrency semantics, SQLite schema/migrations, recovery, task cancellation, destination selection, event lifecycle and OS-specific behavior.
- Android: DownloadManager usage, lifecycle, notifications, runtime permission requests, Share Intent, destination/storage behavior, cancellation/retry, API-level compatibility and root-detection claims.
- Security: URL/redirect SSRF risks, local/private network policy decision, path traversal, filename handling, credentials and signed URL logging, symlink/race/overwrite behavior, temporary-file permissions, dependency risks and browser handoff attack surface.
- Documentation consistency: implemented features vs checkboxes and claims.
- Missing tests and missing platform validation.
- Any compile errors, formatting errors, failing tests or stale CI.

**Deliverable A — Baseline Audit Report:** findings sorted Critical / High / Medium / Low, each with file/line, impact, reproduction/evidence and recommended fix. Distinguish confirmed defects from questions requiring a prototype.

**Deliverable B — Corrected implementation sequence:** dependency-aware milestones, risks and acceptance criteria.

During this first audit, do not refactor or modify source. Do not fix formatting or CI yet. Report first so ChatGPT can independently review the findings.

---

## 4. Target architecture

### Shared Rust transfer core

Rust owns transfer correctness and domain behavior:
- URL/request policy and redirect validation.
- HTTP client configuration and response validation.
- Streaming, progress, cancellation and pause/resume primitives.
- Range negotiation and segmented transfer coordinator.
- Retry policy and error classification.
- Safe temporary files, integrity checks and final publication.
- Download task domain model and deterministic state transitions.
- Core tests with deterministic local HTTP fixtures.

Core must not depend on React, Tauri UI, Android UI, browser APIs or platform-specific storage APIs.

### Desktop — Tauri 2 + React + TypeScript

- Windows, Linux and macOS desktop application.
- Native destination picker and platform notifications.
- Rust core invoked through a narrow, typed command boundary.
- SQLite for durable task metadata, preferences and recovery.
- Queue manager with bounded concurrency and per-task controls.
- Packaging, signing/notarization where applicable, update strategy and uninstall behavior.

### Android — Kotlin + Jetpack Compose

- Native UI and lifecycle-aware platform adapter.
- Integrate shared Rust engine through a documented JNI or UniFFI boundary after a working proof of concept; do not choose a bridge solely by preference.
- Foreground Service for continuous user-visible transfers where required by current Android rules.
- WorkManager only for deferrable work; do not claim it guarantees continuous transfer.
- SAF document picker, MediaStore and app-private storage.
- Share Intent and URL entry.
- Notifications with supported actions.
- Runtime capability inventory and clear reasons for Supported / Permission required / Restricted / Unsupported.
- Root adapter optional and isolated; ordinary downloads never require root.

### Browser integration

- WebExtension for supported Chromium and Firefox browsers.
- Explicit user action to send a selected download to NOVA.
- Secure native messaging or an authenticated, narrowly scoped handoff.
- No blanket traffic interception, browsing-history collection or silent downloads.
- Document installation, permissions and removal.

### Persistence

- Desktop SQLite and Android durable task metadata must represent a consistent domain model.
- Explicit, tested schema migrations.
- Persist URL safely (sensitive query data protected/redacted in logs), destination reference, task state, byte counts, validators, timestamps, retry count and error category.
- Recover interrupted tasks without falsely marking them completed.
- Never mark a partial file completed.

---

## 5. Functional product scope

### P0 — essential download manager

- Add HTTP/HTTPS URL by paste/type.
- Validate URL, scheme, host and redirects.
- Resolve filename safely from Content-Disposition/URL with fallback and sanitization.
- Choose destination; support Unicode filenames and long names within platform limits.
- Detect destination collisions and ask the user; never silently overwrite.
- Queue and bounded concurrent transfers.
- Per-task start, pause, resume, cancel, retry and remove-from-list actions with clear semantics.
- Progress bytes, total bytes when known, speed and ETA only when meaningful.
- Distinguish queued, probing, running, pausing, paused, retry-wait, completed, failed, cancelled and interrupted states.
- Durable history and safe restart recovery.
- Detailed but privacy-safe error messages.
- Local settings and categories/search/filter.

### P1 — performance and advanced control

- Probe range support before segmented transfer.
- Configurable segment count and per-host concurrency limits.
- Adaptive fallback to one stream.
- Bandwidth cap and scheduled downloads.
- Retry/backoff settings.
- Optional checksum verification (user-supplied checksum and supported digest algorithms).
- Duplicate URL/task detection and safe duplicate handling.
- Browser extension and Android share flow.
- Notifications and task-level controls.

### P2 — quality-of-life and ecosystem

- Import/export task list in a documented format.
- Optional download rules/categories by file type.
- Localization and accessibility polish.
- Optional checksum catalog or other features only if privacy/security review approves; no cloud dependency by default.
- Future platform support only after a separate compatibility decision.

Do not add torrent/P2P, DRM circumvention, stealth interception or mandatory cloud services to initial scope.

---

## 6. Transfer-engine correctness requirements

### HTTP and URL safety

- HTTP and HTTPS only in initial release.
- Reject embedded username/password credentials.
- Bound redirects and revalidate every redirect target.
- Do not forward Authorization, cookies or sensitive headers across origins.
- Define and test a policy for loopback, private, link-local and special-use IP ranges; prevent accidental access to local services without a clearly justified user-controlled exception.
- Handle 4xx/5xx distinctly; classify retryable vs permanent failures.
- Respect server response semantics and avoid treating HTML error pages as successful downloads.
- Apply connect/idle/overall timeout policy and reasonable resource limits.
- Avoid leaking full URLs, signed query parameters or credentials into logs.

### Resume

- Persist partial file and metadata safely.
- Resume only when representation identity can be validated with a strong ETag or Last-Modified and valid Range/If-Range semantics.
- Validate 206 status, Content-Range start/end/total, response byte count and validator consistency.
- If server ignores Range (200), validator changes, or metadata is inconsistent, never append blindly; safely restart from zero.
- Handle 416 and unknown total lengths explicitly.
- Ensure partial metadata is written atomically and survives process death.
- Ensure concurrent tasks cannot share or overwrite each other's partial files.
- Cancellation must preserve resumable data only when metadata remains valid.

### Segmented downloads

- Probe with a valid byte-range request.
- Require 206 and consistent Content-Range for every segment.
- Use stable validators and If-Range where applicable.
- Write each segment to isolated bounded ranges/files; verify every segment's exact byte count.
- Prevent overlapping, missing or duplicated ranges.
- Merge only after all segments pass validation.
- Fall back to single-stream when unsupported or unsafe.
- Respect per-host connection caps and server throttling.
- Never claim speed improvement as guaranteed.

### File publication and integrity

- Write to a unique temporary file in the destination filesystem where possible.
- Prevent symlink/path traversal and destination race conditions.
- Never overwrite an existing destination without explicit user confirmation and a safe replace strategy.
- Flush/sync as appropriate before final publication.
- Verify expected length and optional checksum.
- Publish atomically where platform semantics permit; document platform-specific fallback.
- Clean up abandoned temporary files safely without deleting user data.

### Queue and concurrency

- Define state machine and legal transitions.
- Persist queue order and priorities.
- Enforce global and per-host concurrency limits.
- Cancellation/pause of one task must not affect others.
- Retry uses bounded exponential backoff with jitter and respects Retry-After when appropriate.
- Prevent duplicate event handlers, leaked tasks and stale progress updates.
- Ensure app shutdown/restart yields recoverable states.

---

## 7. Android platform requirements

- Define minimum/target SDK and supported Android version matrix before release.
- Use DownloadManager only if its limitations are intentionally accepted; otherwise use shared Rust engine with an appropriate foreground execution adapter. Document the chosen split.
- Request notification permission at the correct runtime moment for API levels that require it.
- Correctly handle foreground service types, declarations, start restrictions and notification actions according to target SDK.
- SAF picker for user-selected destinations; persist URI permissions where supported.
- MediaStore for public Downloads where appropriate; app-private storage for internal data.
- Handle revoked URI permission, storage full, removable storage disconnect and process death.
- Handle battery saver/OEM background restrictions transparently.
- Report capability facts individually; distinguish root indicator, root manager, actual grant and tested operation.
- Root-assisted actions must be opt-in, least privilege, auditable and never needed for normal downloads.
- Test emulator and physical devices across selected API levels and at least one restrictive OEM implementation.

---

## 8. Desktop requirements

- Windows, Linux and macOS builds with native dialogs and correct destination semantics.
- SQLite migrations, transaction boundaries and crash-safe task state.
- Queue manager independent from React component lifetime.
- Application close behavior: continue, minimize-to-tray where supported, or pause safely with clear user choice.
- System notifications and notification permission behavior where relevant.
- Correct handling of filesystem permissions, disk full, removable drives and network-mounted destinations.
- Keyboard accessibility, focus management, screen-reader labels and responsive UI.
- Signed/notarized installers as required by each distribution channel.
- Upgrade, downgrade/rollback and uninstall data-retention policy.

---

## 9. UX and product quality

- Consistent NOVA visual identity across platforms while respecting native conventions.
- Main queue with clear status, filename, size, progress, speed and actions.
- Add URL flow and destination picker.
- Details/error view with actionable guidance.
- Categories, search and filters.
- Settings for concurrency, retries, bandwidth and notifications.
- Capability dashboard on Android.
- No fake percentages, fabricated speed/ETA or optimistic completed state.
- Empty/loading/error states, keyboard navigation and screen-reader support.
- Localization-ready strings; avoid hard-coded UI text where practical.

---

## 10. Security, privacy and compliance gates

- Threat model covering malicious URLs, redirect abuse, local network access, malicious Content-Disposition filenames, symlinks, race conditions, disk exhaustion, compromised browser extension messages, malicious updates and local database exposure.
- Dependency and license review.
- Secrets never committed.
- Logs and diagnostics redact sensitive URL data and filesystem/user identifiers where practical.
- No analytics or telemetry by default.
- Clear local data deletion behavior.
- Least-privilege Android permissions.
- No arbitrary shell execution from remote input.
- Reproducible build instructions and artifact hashes.
- Security review before public release.

---

## 11. Milestones and acceptance gates

### M0 — baseline audit and plan reconciliation
Deliverables: baseline audit, CI failure diagnosis, corrected feature matrix, implementation sequence. No code changes before report review.

### M1 — stabilize Rust core
Implement/fix URL policy, redirect rules, streaming, cancellation, safe file publication, typed errors and deterministic tests.  
**Gate:** format/lint clean; Rust unit and local HTTP integration tests pass; edge cases recorded.

### M2 — durable transfer and resume
Implement robust metadata persistence, Range/If-Range resume, validator changes, cancellation/recovery and bounded retry.  
**Gate:** deterministic tests for server ignoring Range, changed ETag, 206 malformed ranges, 416, interrupted body, missing Content-Length, partial corruption and process restart.

### M3 — desktop product MVP
Complete queue state machine, bounded concurrency, pause/resume/cancel/retry, SQLite migrations/recovery, destination picker, filename safety and event lifecycle.  
**Gate:** Windows/Linux/macOS builds; queue/restart/file safety tests; manual smoke tests per OS.

### M4 — Android product MVP
Finalize SDK policy, storage adapters, notifications, service lifecycle, share intent, capability inventory, task persistence and shared-core integration decision/prototype.  
**Gate:** emulator + physical-device matrix, process death/reboot/background/storage permission tests, ordinary no-root operation proven.

### M5 — segmented transfer and performance
Implement range probe, segmented engine, validation/merge/fallback, per-host limits and bandwidth control.  
**Gate:** deterministic local server tests with valid/invalid ranges, validators, truncation, concurrency and fallback; benchmarks are informative, not correctness proof.

### M6 — browser extension and integration
Implement browser extension and secure native handoff, user consent and supported browser packaging.  
**Gate:** origin/message validation, permission review, explicit user action, install/uninstall tests.

### M7 — product polish
Categories, search, settings, notifications, localization, accessibility, import/export and error UX.  
**Gate:** usability/accessibility smoke test and regression suite.

### M8 — release hardening
Security/dependency/license review, compatibility matrix, signing, installers, Android signing, update/rollback, crash recovery, release notes and support policy.  
**Gate:** all blocking tests pass; no unresolved Critical/High defects; release artifacts and hashes recorded.

A milestone is not complete until its acceptance evidence exists and ChatGPT has reviewed the diff/report. If a platform cannot meet a requirement due to OS restrictions, document the limitation and provide a safe fallback rather than pretending support.

---

## 12. Required CI and test coverage

- Rust: format, clippy (warnings policy explicit), unit tests, deterministic local HTTP integration tests.
- Desktop: TypeScript typecheck, lint, frontend tests, Tauri build checks on Windows/Linux/macOS.
- Android: Gradle lint, unit tests, instrumentation tests, APK/AAB build.
- Extension: type/lint/tests and packaging.
- Security: dependency audit, secret scan, license inventory, static analysis where applicable.
- CI must run relevant checks on pull requests and protected main updates.
- Avoid external download sites as test dependencies; use local deterministic fixtures.
- Do not skip a failed check without an issue, reason, owner and expiry.
- Keep CI output concise but retain complete logs as artifacts.

---

## 13. Release definition of done

Release candidate can be proposed only when:
- All P0 requirements are implemented or explicitly documented as platform-limited with accepted fallback.
- All supported platform builds succeed from a clean checkout.
- Blocking unit, integration, UI and platform tests pass.
- Android has physical-device evidence.
- No Critical or High security/reliability defects remain.
- No known data-loss, silent-overwrite or false-completion defects remain.
- Upgrade/recovery behavior is tested.
- Installer/signing/update process is documented.
- Privacy/security documentation and permissions match actual behavior.
- Release notes, supported-platform matrix, known limitations and artifact SHA-256 values are published.
- ChatGPT audit and owner approval are recorded.

---

## 14. Muse milestone report template

For every milestone report:

1. Repository, branch and exact commit SHA.
2. Milestone and acceptance criteria addressed.
3. Changed files and concise design rationale.
4. Exact commands executed, toolchain versions and host OS.
5. Test/build/lint results with pass/fail/skip counts.
6. Complete failing test names and relevant log excerpts.
7. Platform/device/API matrix and physical test evidence.
8. Generated artifact paths, sizes and SHA-256 hashes.
9. Security and data-loss risks discovered.
10. Known limitations, deferred work and next proposed milestone.
11. Explicit self-assessment: ready for independent audit or not.

Do not report “done” when only code has been written. Use separate labels: implemented, formatted, unit-tested, integration-tested, built, packaged, emulator-tested, physical-device-tested, independently audited and release-approved.

---

## 15. Existing documents to keep synchronized

- `docs/PRODUCT-SPECIFICATION.md`: user-facing scope and acceptance criteria.
- `docs/ARCHITECTURE.md`: actual module boundaries and platform integration.
- `docs/TECHNICAL-DECISIONS.md`: decisions, rejected options and open questions.
- `docs/ROADMAP.md`: milestone status with evidence links/SHAs.
- `docs/SECURITY-AND-PRIVACY.md`: threat model and mitigations.
- `docs/TEST-STRATEGY.md`: tests and release gates.
- `docs/MUSE-TESTER-PROTOCOL.md`: replace the old test-operator-only role with the implementation/audit workflow in this plan or clearly mark it superseded.

Keep the documents truthful. Do not leave contradictory “planned” checkboxes beside implemented code; status must be evidence-backed.

---

## 16. Immediate instruction to Muse

Start with **M0 only**. Audit the current `main` branch at the exact current HEAD. Do not change code, formatting, workflow or documentation during the first pass. Deliver the baseline report and proposed milestone sequence. Wait for independent audit feedback before starting M1.

After M0 approval, own implementation milestone by milestone. ChatGPT will independently audit each milestone and report findings. The owner should receive concise status reports and meaningful decisions, not repeated requests to perform technical steps manually.
