# Technical Decisions

| Area | Decision | Rationale / constraint |
|---|---|---|
| Shared engine | Rust | Strong streaming, memory safety and portable core |
| Desktop UI | Tauri 2 + React + TypeScript | Native shell with web UI and Rust integration |
| Android UI | Kotlin + Jetpack Compose | Native lifecycle, permissions, SAF, notifications and service integration |
| Persistence | SQLite | Local-first task queue and recoverable metadata |
| HTTP | reqwest in Rust | Async HTTP, streaming and TLS support |
| Transfer baseline | Single stream | Correctness before speculative speed optimization |
| Android active transfer | Foreground Service | User-visible ongoing work subject to current Android rules |
| Android deferred work | WorkManager | Deferrable/retryable tasks, not continuous transfer guarantees |
| Storage | Desktop filesystem; Android SAF/MediaStore/app-private | Respect platform storage models |

## Rejected shortcuts
- A single webview app for Android: rejected because it obscures lifecycle and platform integration requirements.
- Root-required operation: rejected because it excludes normal devices and is unnecessary for ordinary downloads.
- Assume root means all capabilities: rejected because SELinux, mount namespaces, OEM policy and Android API restrictions remain relevant.
- Always use multiple connections: rejected because server support, throttling, validators and CDN behavior vary.
- Broad storage permission by default: rejected in favor of scoped storage and user-selected destinations.

## Root feature policy
Root is an optional adapter, not a core dependency. The app separately checks device root indicators, whether a supported root manager is present, whether this app has a grant, and whether the specific operation succeeds. Any root-assisted operation must be explicitly disclosed, least-privilege, auditable and reversible. Normal download workflows must not require root.

## Version policy
Pin toolchains and dependencies in lockfiles. Upgrade dependencies through reviewed changes and run the full test matrix. Do not silently raise minimum OS/API versions.

## Open questions
- Minimum supported Android API level and desktop OS versions must be finalized before first public release.
- Exact Rust bridge will be chosen after a proof of concept.
- Browser extension browser list and store publication requirements are not yet fixed.