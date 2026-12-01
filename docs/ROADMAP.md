# Roadmap

## Implementation status (source only; not build-verified)

### Implemented in the repository
- Rust URL policy and typed errors.
- Single-stream HTTP transfer with progress, cancellation and no-clobber publication.
- Validator-backed resume using Range / If-Range, strong ETag or Last-Modified, Content-Range checks, and retained partial files.
- Bounded retry with exponential backoff for transient network and server errors.
- Desktop Tauri/React shell, SQLite history, three concurrent transfer slots, queued/running state events, cancellation and resume controls.
- Android Compose shell, Android DownloadManager integration, share intent, notification permission request, cancel and retry actions, and root-indicator wording that does not claim verified root access.

### Still required before release
- Automated Rust unit/integration tests and all platform builds.
- Range probe and multi-connection segmented downloads.
- Desktop pause control, per-task queue priorities, bandwidth limits and scheduler.
- Android SAF destination picker, durable app-level history, advanced permission/background capability matrix, and shared Rust engine integration.
- Browser extension and secure desktop handoff.
- Checksum verification, duplicate-destination protection, robust filename/content-disposition handling.
- Windows/macOS/Linux installers, Android signing, update flow, accessibility/localization, security/dependency review and real-device testing.

No item is release-complete until its relevant build/test evidence is recorded.

## Phase 0 — Foundation
- [x] Repository initialized.
- [ ] Product and architecture documentation committed.
- [ ] Rust workspace and CI baseline.
- [ ] Threat model and test protocol.

## Phase 1 — Rust core MVP
- [ ] URL validation and typed errors.
- [ ] Single-stream HTTP download.
- [ ] Progress, cancellation and safe temporary-file publication.
- [ ] Unit tests and local HTTP integration fixtures.

## Phase 2 — Desktop MVP
- [ ] Tauri 2 shell and React/TypeScript UI.
- [ ] Add URL, destination picker and queue.
- [ ] Pause/cancel and progress display.
- [ ] SQLite persistence and restart recovery.
- [ ] Windows, Linux and macOS packaging smoke tests.

## Phase 3 — Android MVP
- [ ] Kotlin / Compose host.
- [ ] Runtime capability inventory and status explanation.
- [ ] Share intent and URL entry.
- [ ] SAF/MediaStore destination support.
- [ ] Foreground Service and notification controls.
- [ ] Validate on emulator and physical devices across selected API levels.

## Phase 4 — Reliability and advanced transfers
- [ ] Retry/backoff policy.
- [ ] ETag / Last-Modified-aware resume.
- [ ] Range probe and segmented transfer with strict validation.
- [ ] Integrity verification and recovery tests.

## Phase 5 — Product features
- [ ] Categories, search and filters.
- [ ] Bandwidth scheduling and per-task limits.
- [ ] Browser extension and explicit handoff.
- [ ] Localization, accessibility and preferences.

## Phase 6 — Release hardening
- [ ] Security review and dependency audit.
- [ ] OS/API/device compatibility matrix.
- [ ] Installer/signing/update strategy.
- [ ] Release notes, support policy and reproducible build instructions.

## Definition of done
A phase is complete only when code is reviewed, formatting/lint passes, automated tests pass, relevant platform builds succeed, and evidence is recorded. Physical-device testing is mandatory for Android lifecycle, notifications, storage and background behavior.