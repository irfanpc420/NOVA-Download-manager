# Architecture

## System overview

    React + TypeScript UI
            | Tauri commands
    Desktop host (Tauri 2)
            |
    Shared Rust transfer core ---- SQLite persistence

    Android UI (Kotlin / Compose)
            | Android services + platform adapters
    JNI / UniFFI boundary (decision pending prototype)
            |
    Shared Rust transfer core

    Browser extension -> explicit native messaging / handoff
    Android share sheet -> Android app

## Layer responsibilities

### Rust core
- URL and request validation.
- HTTP client policy, transfer streaming, cancellation and progress.
- Safe destination and temporary-file handling.
- Range negotiation and resume validation in a later phase.
- Domain types and deterministic state transitions.
- No direct dependency on Android UI, Tauri UI or browser APIs.

### Desktop host
- Window lifecycle, native dialogs, notifications and OS integration.
- Invoke core operations through a narrow command boundary.
- Store desktop-specific preferences and SQLite database.
- Package per operating system and architecture.

### Android host
- Kotlin / Jetpack Compose UI and lifecycle ownership.
- Foreground Service for active user-visible transfers; notification controls.
- WorkManager only for deferrable work, not as a substitute for a continuously running transfer service.
- SAF document picker, MediaStore and app-private storage adapters.
- Runtime permissions, battery/background restrictions and capability inventory.
- Root integration is optional, isolated and disabled unless user explicitly grants it.

### Persistence
- SQLite stores task metadata, state, destination URI/path, byte counts and timestamps.
- Resume validators (strong ETag / Last-Modified) and the total size live in a `.nova-meta`
  sidecar file next to the `.nova-part` partial download — NOT in SQLite. (An earlier
  version of this document claimed validators were stored in SQLite; that was wrong.
  The sidecar is keyed by a versioned SHA-256 digest of the URL, see
  `core/src/resume.rs::sidecar_key`.)
- Temporary file contents remain on the selected local storage.
- Database schema changes use explicit migrations.
- Secrets and signed URLs must not be copied into logs or crash reports.

## Transfer lifecycle

1. Parse and validate URL.
2. Create a queued task and persist it.
3. Resolve destination and verify writable access.
4. Issue request and validate final response.
5. Stream to a same-directory temporary file while reporting progress.
6. Verify expected length when known.
7. Publish without overwriting an existing file.
8. Persist completed state and emit completion event.

Failure handling must persist the actual state and preserve enough diagnostics for user recovery without leaking sensitive URL query parameters.

## HTTP policy
- HTTPS preferred; HTTP remains supported when explicitly supplied by the user.
- Redirects are bounded and final URLs are revalidated.
- Do not forward credentials across origins.
- Single stream is the baseline.
- Segmentation requires valid 206 responses, consistent Content-Range, validators and If-Range behavior.
- If a range request is ignored or validators change, stop segmented mode and restart safely as a single stream.

## Android capability subsystem
Each capability provider returns a typed result containing status, reason, required permission or settings action, API-level constraints, and last-checked time. UI renders these facts; it does not independently infer support.

## Boundary and dependency rules
- Core must not call platform APIs.
- Platform adapters must not duplicate transfer correctness logic.
- UI must not write transfer files directly.
- SQLite access is behind a repository interface.
- Browser integration is explicit and permission-scoped.

## Architecture decisions still requiring prototypes
- Rust-to-Android bridge: compare JNI and UniFFI for build complexity, ABI coverage, cancellation and callback ergonomics.
- Desktop SQLite ownership and Tauri plugin boundaries.
- Whether browser extension uses native messaging on each desktop OS.
- Cross-platform file publication semantics, especially Android content URIs.