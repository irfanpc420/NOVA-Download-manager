# NOVA Download Manager

Cross-platform, local-first download manager for Windows, Linux, macOS and Android.

**Status:** active implementation, not release-ready. A Rust HTTP transfer core, validator-backed single-stream resume, Tauri desktop shell, SQLite history, three-slot desktop queue, and native Android DownloadManager adapter are present. No build, automated test, package, or physical-device validation has been run yet.

## Architecture
- Shared transfer engine: Rust workspace.
- Desktop: Tauri 2 + React + TypeScript.
- Android: native Kotlin + Jetpack Compose using Android DownloadManager for OS-managed background transfers. Custom Rust engine integration, SAF destination picker, and a dedicated foreground-service adapter remain future work.
- Desktop persistence: SQLite download history. Android transfer records are currently owned by Android DownloadManager. No mandatory account or cloud backend.
- Desktop browser integration is opt-in; Android receives URLs through Share Intents.

## Android capability reporting
At runtime, inspect API level, permissions, storage access, background restrictions, and root availability and grant state. Report each capability as Supported, Permission required, Restricted, or Unsupported, with a reason. Root is optional; ordinary downloads must work without it. Never infer a capability solely from a rooted-device indicator.

## Transfer correctness
Current Rust core uses a single HTTP stream. Resume uses Range + If-Range with a strong ETag or Last-Modified validator, validates Content-Range and byte counts, retains partial data on cancellation, and falls back to a clean restart if the server ignores Range. Segmented transfers are not implemented yet.

## Repository map
- `core/`: platform-independent Rust transfer core.
- `apps/desktop/`: Tauri 2 + React desktop app (implementation in progress).
- `apps/android/`: Kotlin + Compose Android app (implementation in progress).
- `apps/extension/`: planned browser extension (not implemented yet).
- `docs/`: product, architecture, security, roadmap and testing specifications.

## Delivery roadmap
1. Foundation and CI.
2. Rust core: URL policy, streaming, cancellation, safe publication and validator-backed resume.
3. Desktop MVP, persistent three-slot queue and recovery.
4. Android MVP, runtime capability inventory and native storage/service adapters.
5. Retry, integrity verification and range-aware segmented transfers.
6. Queue UX, categories, scheduling and bandwidth limits.
7. Browser/share integration.
8. Hardening, packaging and release testing.

## Project roles
**ChatGPT is the project's operational technical owner and independent auditor. Muse is the lead engineer and primary implementer. The human user remains the ultimate repository/product owner and approves scope changes and public release.** Muse must first complete a read-only baseline audit, then implement approved milestones. ChatGPT audits each milestone's actual diff and evidence. See `docs/IMPLEMENTATION-PLAN-FOR-MUSE.md` and `docs/MUSE-TESTER-PROTOCOL.md`.

## Current limitations
- Resume is single-stream; segmented/multi-connection transfer is not implemented.
- Desktop queue currently allows up to three simultaneous transfers; pause and per-task scheduling are not implemented.
- Android uses the platform DownloadManager, so custom pause/resume and shared Rust-engine parity are not available yet. Cancel removes the platform download; retry enqueues a new platform request.
- Browser extension, bandwidth shaping, checksum verification, signed installers and update flow are not implemented.

## Quality gates
Track implementation, formatting/lint, unit tests, integration tests, packaging, emulator tests and physical-device tests separately. Compilation alone is not proof of correctness. See `docs/MUSE-TESTER-PROTOCOL.md`.

## Documents
- [Product specification](docs/PRODUCT-SPECIFICATION.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Technical decisions](docs/TECHNICAL-DECISIONS.md)
- [Roadmap](docs/ROADMAP.md)
- [Security and privacy](docs/SECURITY-AND-PRIVACY.md)
- [Test strategy](docs/TEST-STRATEGY.md)
- [Master implementation plan for Muse](docs/IMPLEMENTATION-PLAN-FOR-MUSE.md)
- [Muse implementation and audit workflow](docs/MUSE-TESTER-PROTOCOL.md)
- [Contributing](CONTRIBUTING.md)