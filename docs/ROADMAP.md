# Roadmap

## Implementation status (M1 baseline remediation, 2026-12-02)

M1 verified on the connected laptop (branch `m1-baseline-remediation`):
Rust `cargo fmt` / `cargo test --workspace` (43 tests) / `cargo clippy -D warnings`
all pass; desktop frontend `npm run build` passes; Android
`./gradlew :app:testDebugUnitTest :app:assembleDebug` passes (11 unit tests).
The Tauri backend cannot be type-checked on that laptop (missing GTK system
libraries — see below); its `cargo check` runs in CI instead. CI has not run
on the branch yet — opening the PR triggers it.

### Implemented in the repository
- Rust URL policy and typed errors.
- Single-stream HTTP transfer with progress, cancellation and no-clobber publication.
- Validator-backed resume using Range / If-Range, strong ETag or Last-Modified, Content-Range checks, and retained partial files.
- Bounded retry with exponential backoff for transient network and server errors.
- Desktop Tauri/React shell, SQLite history, three concurrent transfer slots, queued/running state events, cancellation and resume controls.
- Android Compose shell, Android DownloadManager integration, share intent, notification permission request, cancel and retry actions, and root-indicator wording that does not claim verified root access.

### Implemented in M1 (branch `m1-baseline-remediation`, 2026-12-02)
- CI covers the Rust core (fmt/test/clippy), the Tauri backend (fmt/check/clippy
  via `--manifest-path` after installing its system dependencies), the desktop
  frontend (`npm ci` + build), and Android (unit tests + debug APK). The Tauri
  backend is excluded from the Cargo workspace — it cannot be built on machines
  without the GTK system libraries, and making it a workspace member broke
  `cargo test --workspace` there.
- SSRF policy with explicit public-address ranges, a policy DNS resolver as the
  client's only address source (no DNS-rebinding gap), redirect re-validation,
  and no auth/cookie headers across origins. Integration tests cover IPv4/IPv6,
  localhost, private, link-local, public hostnames, redirects and resolution
  failures.
- Resume correctness: HTTP 416 handling (complete partial finalizes, anything
  else restarts from byte zero), 206 validation (incl. missing Content-Length),
  invalid-sidecar discard, and a desktop "retry fresh" action.
- Transfer-size policy (opt-in cap, no arbitrary default) and free-space
  preflight + periodic checks, on both the resumable and one-shot paths.
- Stable versioned resume identity (SHA-256, `v1-` prefix) replacing
  `DefaultHasher`; bounded idle timeout on both paths; the retry loop no
  longer contains an `unreachable!`.
- Android filename sanitization on the add and retry paths, with unit tests
  proving a crafted URL cannot escape the app-private destination directory.

### Still required before release
- Automated Rust unit/integration tests and all platform builds. (M1: Rust +
  Android verified on the laptop; Tauri backend check and full CI runs are
  still pending on the PR.)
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
- [x] Rust workspace and CI baseline. (M1: workflows cover core + Tauri + frontend + Android; CI run pending on the PR.)
- [ ] Threat model and test protocol.

## Phase 1 — Rust core MVP
- [x] URL validation and typed errors.
- [x] Single-stream HTTP download.
- [x] Progress, cancellation and safe temporary-file publication.
- [x] Unit tests and local HTTP integration fixtures. (M1: 43 Rust tests — 20 unit + 23 integration; run on the laptop, CI pending on the PR.)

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