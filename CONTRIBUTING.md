# Contributing

## Development principles
- Keep the Rust core independent of UI and platform APIs.
- Prefer typed errors and explicit state transitions.
- Add deterministic tests for every correctness-sensitive change.
- Avoid broad permissions and implicit network behavior.
- Document platform-specific limitations rather than hiding them.

## Pull requests
- Describe the user-visible behavior and affected platforms.
- Include tests and exact commands run.
- Note migrations, permissions, security impact and compatibility changes.
- Do not mark physical-device validation complete without device evidence.

## Code ownership
The project maintainer owns implementation decisions and commits. Muse may execute tests and report evidence only.