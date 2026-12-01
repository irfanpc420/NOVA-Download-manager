# Product Specification

## Goal
NOVA Download Manager is a local-first download manager for Windows, Linux, macOS and Android. It prioritizes predictable transfers, transparent platform limits, recoverability and user control over claims of maximum speed.

## Primary users and jobs
- Add a download from a pasted URL, desktop browser handoff, or Android share sheet.
- Choose a destination and see the actual transfer state and progress.
- Pause, resume, cancel, retry and inspect failures.
- Organize downloads into a queue and categories.
- Recover safely after process or device interruption where the server and platform permit it.

## MVP scope
- HTTP and HTTPS downloads.
- Single-stream transfer first; validated range-based segmentation is a later capability.
- Queue with queued, running, paused, completed, failed and cancelled states.
- Progress by bytes when a trustworthy content length exists; otherwise show indeterminate progress.
- Destination selection, duplicate protection and safe temporary-file handling.
- Local persistence of task metadata and restart recovery.
- Desktop clients for Windows, Linux and macOS.
- Android share-to-download, runtime capability report, notification and user-visible foreground transfer.

## Later capabilities
- Retry with bounded exponential backoff and user-configurable policy.
- Resume with ETag / Last-Modified validation and HTTP Range / If-Range.
- Optional segmented transfers only when the origin demonstrably supports byte ranges.
- Bandwidth limits, scheduled downloads, categories, checksums and browser extension.

## Explicit non-goals
- No DRM, paywall, authentication-wall or access-control circumvention.
- No hidden browser traffic interception or silent downloads.
- No mandatory cloud account, remote telemetry backend or server-side storage.
- No claim that root bypasses Android sandboxing or OEM restrictions.
- No torrent/P2P support in the initial product.

## Functional requirements
1. Validate URLs and reject unsupported schemes and embedded credentials.
2. Create a task before transfer and persist state transitions.
3. Never silently overwrite an existing destination.
4. Write to a temporary file in the destination directory and publish only after successful completion.
5. Surface HTTP errors, disk errors, permission failures and cancellation distinctly.
6. Treat missing Content-Length as unknown progress, not zero bytes.
7. Resume only after validating the remote representation; otherwise restart safely.
8. Expose the Android capability status and reason for every platform-dependent feature.

## Android capability vocabulary
- Supported: available now under current device and app conditions.
- Permission required: platform supports it but the user must grant a named permission or special access.
- Restricted: OS, OEM, battery policy or lifecycle constraints can prevent reliable operation.
- Unsupported: API level or device capability does not provide the feature.

Capability checks must be feature-specific. Root detection, root grant verification and actual operation success are separate facts. Never advertise a capability from a heuristic alone.

## UX principles
- Explain why an action is unavailable and how to enable it, where possible.
- Do not request broad storage or accessibility permissions by default.
- Show transfer speed, bytes transferred, total bytes (if known), ETA only when statistically meaningful, and current state.
- Make destructive actions explicit; cancellation and deletion are distinct.
- Preserve user-selected destinations and preferences locally.

## Acceptance criteria for MVP
- A valid HTTP(S) URL downloads to the selected destination without corrupting existing files.
- Invalid URL, HTTP error, inaccessible destination and insufficient storage produce actionable errors.
- Progress updates are monotonic and byte-accurate for received data.
- App restart does not mislabel an incomplete temporary file as completed.
- Android reports runtime permission/background/storage states accurately on the tested API/device matrix.
- No feature is marked complete without unit, integration and platform validation evidence.