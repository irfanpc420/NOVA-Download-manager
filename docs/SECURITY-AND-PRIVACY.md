# Security and Privacy

## Security objectives
- Protect local files from accidental overwrite or partial publication.
- Prevent unsafe URL parsing, redirect abuse and credential leakage.
- Keep user data local by default.
- Minimize Android permissions and root privileges.
- Make external integrations explicit and revocable.

## URL and HTTP handling
- Accept only HTTP and HTTPS schemes in the initial release.
- Reject embedded username/password credentials.
- Bound redirects and revalidate every final URL.
- Do not forward Authorization headers or cookies across origins.
- Avoid logging full URLs; query strings may contain bearer tokens or signed credentials.
- Enforce reasonable connection and transfer timeouts, response-size policy and redirect limits.
- Treat Content-Length as advisory until verified against bytes received.

### Implemented protections (M1 baseline remediation, 2026-12-02)
- **SSRF policy (`core/src/url_policy.rs`, `core/src/net.rs`):** explicit
  allowlist logic for public addresses — loopback, private (10/8, 172.16/12,
  192.168/16), link-local (169.254/16, incl. the 169.254.169.254 cloud-metadata
  address), CGNAT (100.64/10), documentation/benchmark/reserved ranges, and
  the IPv6 equivalents (loopback, ULA, link-local, documentation, Teredo,
  ORCHID, NAT64-embedded IPv4) are all refused for literal IPs *and* for
  resolved DNS addresses, on the initial URL and on every redirect target
  (at most 10 redirects, each re-validated). The client never sends
  Authorization or cookie headers, so there is nothing sensitive to leak
  across origins on redirect.
- **DNS-rebinding mitigation:** the HTTP client uses a custom `PolicyResolver`
  as its *only* source of addresses — the address the socket connects to is
  always one the policy approved. A preflight DNS lookup alone would leave a
  rebinding gap (the name can resolve differently when the client resolves
  it again), so no preflight-only check is used anywhere.
- **Loopback test hatch:** `TransferOptions::allow_loopback` is `false` by
  default and production call sites must never enable it. Integration tests
  use `TransferOptions::for_tests()`, which allows loopback only so the
  local test HTTP server on 127.0.0.1 is reachable; every other non-public
  address stays blocked in tests.
- **Transfer-size policy (`core/src/limits.rs`):** `TransferOptions::
  max_transfer_bytes` is opt-in (`None` by default — a download manager must
  stay usable for large legitimate files; there is deliberately no arbitrary
  small global cap). A known total above the cap is refused before any byte
  is written; an unknown-length transfer is refused mid-stream as soon as
  received bytes pass the cap.
- **Free-space checks (`core/src/limits.rs`):** the destination filesystem
  must hold the remaining bytes plus a 16 MiB reserve before the transfer
  starts, and free space is re-checked every 64 MiB received, because the
  disk can fill up mid-transfer. A failed check on the resumable path keeps
  the partial data, so the user can free space and resume.
- **Idle timeout:** no data for `TransferOptions::idle_timeout` (default 60s)
  fails the transfer with a typed `IdleTimeout` error — for both the response
  headers and the body stream, on both the resumable and one-shot paths.
  The partial is flushed and retained, so a retry resumes.
- **Resume correctness (`core/src/resume.rs`):** HTTP 416 is handled with
  `Content-Range: bytes */N` — a complete, validated partial finalizes
  directly, anything else discards the invalid partial state and restarts
  from byte zero (never wedging on 416 forever, never appending a 200 body
  to a partial). 206 responses are validated against the requested offset,
  the saved validators, and the expected byte count (from Content-Length,
  or from Content-Range when Content-Length is absent). Invalid sidecars are
  discarded, and the desktop UI/API expose `discard_partial` ("retry fresh").
- **Resume identity (`core/src/resume.rs`):** sidecars are keyed by a stable
  versioned digest — `v1-` + the first 16 hex chars of SHA-256(URL). The
  previous `DefaultHasher` scheme is not stable across Rust versions; its
  sidecars (bare 16-hex key) are unreadable under the new scheme and are
  removed on the next resumable attempt for the same destination name.

## File safety
- Never overwrite an existing destination silently.
- Use a temporary file in the destination directory where possible.
- Publish only after successful transfer and validation.
- Restrict generated filenames and prevent path traversal.
- Handle disk-full, permission revocation and process termination explicitly.

### Implemented file safety (M1 baseline remediation, 2026-12-02)
- **Android filenames (`apps/android/.../FileNameSanitizer.kt`):** every
  filename derived from a URL or a stored title is sanitized before it
  reaches `DownloadManager.setDestinationInExternalFilesDir` — on both the
  add-download path and the retry path. Percent-encoding is decoded first
  (so `%2F`/`%5C`/`%00` cannot smuggle in a separator or a NUL byte), then
  separators and control characters become `_`, dot segments (`.`, `..`)
  fall back to `nova-download`, Windows-reserved names (CON, PRN, AUX, NUL,
  COM1–9, LPT1–9, with or without an extension) are prefixed with `_`,
  trailing dots/spaces are stripped, and names are capped at 200 bytes
  (under the 255-byte filesystem limit) without splitting a UTF-8 sequence.
  Unit tests prove a crafted URL cannot escape the app-private destination
  directory (the resolved path must stay inside it).
- **Desktop filenames** are taken from the user-chosen destination path, not
  from the URL; the resumable path publishes by hard-link (atomic, fails
  rather than replacing an existing file) and never overwrites silently.

## Android permissions and root
- Request permissions only at the point of need and explain why.
- Prefer SAF, MediaStore and app-private storage over broad storage access.
- Explain notification and battery/background settings requirements.
- Root is optional and disabled for normal operation.
- Verify each root grant and operation separately; never assume root based on a filesystem heuristic alone.
- Do not run arbitrary shell commands supplied by a URL, filename or remote server.

## Browser and external handoff
- Browser integration must be user-triggered and narrowly permissioned.
- Validate native messaging origin and message schema.
- Do not intercept all traffic or collect browsing history.

## Privacy
- No mandatory account or cloud sync.
- No analytics by default in the MVP.
- Redact sensitive URL fields in logs and diagnostic bundles.
- Provide local task deletion and clear-data behavior.

## Explicit prohibited behavior
No DRM circumvention, paywall bypass, credential theft, hidden persistence, stealth interception, or bypassing OS security boundaries.

## Security review checklist
- URL parser and redirect policy tests.
- Path traversal and filename collision tests.
- Dependency audit and lockfile review.
- Permission minimization review.
- Root adapter review and command allowlist.
- Sensitive-data logging scan.
- Browser messaging origin validation.