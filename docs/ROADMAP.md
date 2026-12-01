# Roadmap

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