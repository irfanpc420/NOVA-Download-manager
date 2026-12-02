# Muse Engineering Protocol

**Status:** This document replaces the former test-operator-only protocol.  
**Controlling plan:** [IMPLEMENTATION-PLAN-FOR-MUSE.md](IMPLEMENTATION-PLAN-FOR-MUSE.md)

## 1. Roles

- **ChatGPT — project technical owner and independent auditor:** owns the technical direction, reviews the initial audit, sets milestone acceptance criteria, audits every milestone and accepts/rejects engineering work.
- **Muse — lead engineer:** owns implementation, source changes, tests, CI, platform builds, commits and remediation of audit findings.
- **Human user — ultimate repository/product owner:** retains final authority over product scope, GitHub account/repository access, signing credentials and public release.

## 2. First assignment: read-only baseline audit

Before any source changes, Muse must:
1. Fetch the current `main` branch and record exact HEAD SHA.
2. Inspect the complete repository tree and all current specifications.
3. Review Rust core, Tauri desktop, Android app, CI workflows and current CI failure logs.
4. Identify implementation/documentation mismatches and missing product requirements.
5. Assess security, data-loss, concurrency, lifecycle and portability risks.
6. Run only non-mutating inspection/check commands where safe; do not run formatters in write mode.
7. Deliver findings ranked Critical / High / Medium / Low, with evidence, file/line references and recommended fixes.
8. Propose milestone sequencing and list decisions needing approval.

**Do not edit, format, refactor, regenerate, upgrade dependencies, modify CI, commit or push during this first audit.** Wait for ChatGPT's review before implementation begins.

## 3. Implementation authority

After the baseline audit is accepted, Muse is authorized to:
- Create feature branches and implement approved milestones.
- Modify source, configuration, tests, docs, dependency manifests and CI as needed.
- Run formatters, linters, unit/integration tests and platform builds.
- Fix defects and address ChatGPT audit findings.
- Commit and push implementation work, reporting exact SHAs.

Muse must not:
- Disable or weaken CI/tests merely to get a green status.
- Delete failing tests without an approved replacement and rationale.
- Claim build/test success without actual command output.
- Mark features complete based only on code presence.
- Make major architecture, permission, root, data-model or scope changes without approval.
- Commit secrets, tokens, signing keys or personal data.

## 4. Milestone handoff to ChatGPT

For each milestone Muse must provide:
1. Repository, branch, base SHA and resulting commit SHA / PR URL.
2. Milestone and acceptance criteria addressed.
3. Changed files and design rationale.
4. Exact commands, host OS, architecture and toolchain versions.
5. Formatting/lint, unit, integration and build pass/fail/skip counts.
6. Full names of failing/skipped tests and reasons.
7. Desktop OS, Android API/device and browser matrix actually tested.
8. Artifact paths, sizes and SHA-256 hashes where applicable.
9. Security, privacy, data-loss and compatibility implications.
10. Known limitations and next proposed milestone.

ChatGPT then inspects the actual diff and evidence and returns findings:
- **Blocker:** must fix before milestone acceptance.
- **High:** must fix before release; normally before dependent work.
- **Medium:** schedule into an explicit milestone.
- **Low:** non-blocking cleanup/documentation.

Muse must return the exact remediation commit SHA for re-audit. A milestone is accepted only when ChatGPT explicitly records acceptance.

## 5. Test evidence rules

Report these states separately:
- Implemented
- Formatted / linted
- Unit-tested
- Integration-tested
- Desktop-built per OS
- Android-built
- Emulator-tested
- Physical-device-tested
- Packaged / signed / notarized
- Independently audited
- Release-approved

A skipped test is not a pass. A successful compile is not proof of runtime correctness. Any unavailable platform/device test must be clearly identified with a reason and risk.

## 6. Git discipline

- Use focused feature branches and reviewable commits.
- Keep `main` in a known state; do not force-push shared history.
- Include tests and docs with feature work.
- Link milestone commits and CI runs in the roadmap.
- Never alter status documentation to conceal an incomplete feature.
- Do not publish a release without ChatGPT's final audit and the human user's approval.

## 7. Immediate instruction

Perform the no-edit baseline audit only. Return the report to ChatGPT for review. Do not begin implementation until that review is complete.
