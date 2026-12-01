# Test Strategy

## Evidence levels
Report these independently: implemented, formatted/linted, unit-tested, integration-tested, packaged, emulator-tested and physical-device-tested.

## Rust core
- URL parser: schemes, credentials, malformed ports, fragments and redirects.
- HTTP: success, 4xx/5xx, missing length, chunked responses, slow streams and connection loss.
- File handling: existing destination, unwritable directory, disk-full simulation, Unicode names and long names.
- Progress: monotonic byte counts and unknown total handling.
- Cancellation and error cleanup.
- Range support later: 200 vs 206, malformed Content-Range, changed ETag, ignored Range and If-Range mismatch.

## Desktop
- Queue state transitions and persistence.
- Restart recovery and stale temporary files.
- Native file picker, notifications and packaging per OS.
- Keyboard navigation and accessibility smoke tests.

## Android
- API-level matrix for permissions and scoped storage.
- Share intents from browsers and file managers.
- Foreground Service notification and action behavior.
- Screen-off, app background, process death, reboot and battery saver scenarios.
- SAF URI revocation and MediaStore behavior.
- Root absent, root present/no grant, grant denied and grant approved; verify only documented features.
- OEM-specific background restrictions documented per tested device.

## Test fixture rules
- Prefer deterministic local HTTP test servers.
- Never depend on third-party download websites for CI.
- Do not use copyrighted or sensitive payloads as fixtures.
- Record exact commands, versions, device/API and logs.

## Release gate
All blocking tests must pass. Any skipped or flaky test must be listed with reason and owner. A build artifact alone is not proof of correct runtime behavior.