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

## File safety
- Never overwrite an existing destination silently.
- Use a temporary file in the destination directory where possible.
- Publish only after successful transfer and validation.
- Restrict generated filenames and prevent path traversal.
- Handle disk-full, permission revocation and process termination explicitly.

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