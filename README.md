# NOVA Download Manager

Cross-platform, local-first download manager for Windows, Linux, macOS and Android.

**Status:** early foundation. The Rust core is scaffolding plus an initial HTTP streaming implementation; it has not yet been built or tested in CI or on a device.

## Architecture
- Shared transfer engine: Rust workspace.
- Desktop: Tauri 2 + React + TypeScript.
- Android: native Kotlin + Jetpack Compose; Foreground Service for active user-visible transfers, WorkManager for deferrable work, and SAF/MediaStore storage adapters.
- Local persistence: SQLite (integration planned). No mandatory account or cloud backend.
- Desktop browser integration is opt-in; Android receives URLs through Share Intents.

## Android capability reporting
At runtime, inspect API level, permissions, storage access, background restrictions, and root availability and grant state. Report each capability as Supported, Permission required, Restricted, or Unsupported, with a reason. Root is optional; ordinary downloads must work without it. Never infer a capability solely from a rooted-device indicator.

## Transfer correctness
Start with a single HTTP stream. Enable segmented downloads only after validating byte-range support (206), consistent Content-Range, stable ETag/Last-Modified validators and If-Range behavior. Fall back safely to one stream. Resume only when the remote representation is validated.

## Repository map
- `core/`: platform-independent Rust transfer core.
- `apps/desktop/`: planned Tauri desktop app.
- `apps/android/`: planned native Android app.
- `apps/extension/`: planned browser extension.
- `docs/`: product, architecture, security, roadmap and testing specifications.

## Delivery roadmap
1. Foundation and CI.
2. Rust core: URL policy, single-stream transfer, progress, cancellation and safe publication.
3. Desktop MVP and persistent queue.
4. Android MVP, runtime capability inventory and native storage/service adapters.
5. Resume/recovery, retry, integrity and range-aware segmented transfers.
6. Queue UX, categories, scheduling and bandwidth limits.
7. Browser/share integration.
8. Hardening, packaging and release testing.

## Project roles
ChatGPT maintains product decisions, source, tests, docs and commits. Muse is a test operator only: fetch an exact commit, build, run tests, install instructed builds and report commands/logs/results. Muse must not modify or commit source or documentation.

## Quality gates
Track implementation, formatting/lint, unit tests, integration tests, packaging, emulator tests and physical-device tests separately. Compilation alone is not proof of correctness. See `docs/MUSE-TESTER-PROTOCOL.md`.

## Documents
- [Product specification](docs/PRODUCT-SPECIFICATION.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Technical decisions](docs/TECHNICAL-DECISIONS.md)
- [Roadmap](docs/ROADMAP.md)
- [Security and privacy](docs/SECURITY-AND-PRIVACY.md)
- [Test strategy](docs/TEST-STRATEGY.md)
- [Muse tester protocol](docs/MUSE-TESTER-PROTOCOL.md)
- [Contributing](CONTRIBUTING.md)