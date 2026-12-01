# NOVA Download Manager

Cross-platform, local-first download manager for Windows, Linux, macOS and Android.

## Architecture
- Shared Rust transfer core.
- Desktop: Tauri 2 + React + TypeScript.
- Android: native Kotlin + Jetpack Compose, Foreground Service for active transfers, WorkManager for deferrable work, SAF/MediaStore storage adapters.
- SQLite local persistence; no mandatory account or cloud backend.
- Opt-in browser extension on desktop; Android Share Intents.

## Android capability reporting
Detect API level, permissions, storage access, background restrictions, and root availability/grant at runtime. Label each capability Supported, Permission required, Restricted, or Unsupported. Root is optional; ordinary downloads must work without it. Never infer support solely from a rooted-device indicator.

## Transfer correctness
Start with single-stream HTTP. Enable segmented downloads only after validating byte-range support (206), stable ETag/Last-Modified validators and If-Range behavior. Safely fall back to one stream. Resume only when the remote representation is validated.

## Delivery roadmap
1. Product, architecture, security and CI foundation.
2. Rust core: validation, single-stream transfer, progress, cancellation and safe writes.
3. Desktop MVP.
4. Android MVP and runtime capability inventory.
5. Resume/recovery, retries, integrity and range-aware segmentation.
6. Queue UX, categories, scheduling and bandwidth limits.
7. Browser/share integration.
8. Hardening, packaging and release testing.

## Roles
ChatGPT maintains product decisions, source, tests, docs and commits. Muse is test operator only: build, run tests, install instructed builds and report commands/logs/results; it must not modify or commit source or docs.

## Quality gates
Track implementation, formatting/lint, unit tests, integration tests, packaging, emulator tests and physical-device tests separately. Never report a feature complete based on compilation alone.

See docs/ for detailed specifications and protocols. Project is at planning/foundation stage; no release is available yet.
