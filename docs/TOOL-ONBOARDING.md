# Tool Onboarding

The process for adding a tool to the CIPHERX registry (Phase 3 §49).

No tool is added merely because its GitHub repository exists. Every field
must be verifiable, and accuracy beats catalog size.

## Process

1. **Identify the official project** — find the authoritative upstream source
   (project homepage, official repository, or the Termux package that wraps
   it).
2. **Verify source** — confirm `source.type` (`termux-package`,
   `official-release`, …) and record only official, https URLs (§8, §9).
3. **Verify license** — read the upstream license; record the SPDX
   expression. If it cannot be verified, use `license.status: unknown` (which
   flags `LICENSE_REVIEW_REQUIRED`) — never guess (§10).
4. **Verify supported architectures** — check the upstream release/package
   for real `aarch64`/`armv7`/`x86_64`/`x86` support. Do not assume a Linux
   binary works on Android because the CPU matches (§15).
5. **Verify Termux compatibility** — `native`, `patched`, `source-build`,
   `limited`, or `unsupported`, honestly (§16, §29).
6. **Determine installation method** — the strategy only; the installer
   implements it later (§19).
7. **Determine dependencies** — runtime executables, build dependencies,
   system packages, and references to other registry tools (§20).
8. **Determine binary** — the executable names the tool provides (§21).
9. **Determine verification method** — binary + single safe version flag
   (§23).
10. **Determine update method** — how updates will eventually flow (§22).
11. **Add the registry entry** — one YAML file in `registry/tools/`, plus
    `aliases`/`tags`/`provenance` (with `record_reviewed` date).
12. **Run the validator** — `cipherx registry validate` must report VALID.
13. **Run tests** — `cargo test` (the embedded registry is re-validated by
    the suite).
14. **Review security implications** — `requirements.root`, `security.*`,
    `usage.mode`, and hardware requirements get explicit review (§17, §26,
    §27).

## Checklist summary

```text
[ ] Official project identified
[ ] Source type + https URLs verified
[ ] License verified (or explicitly flagged unknown)
[ ] Architectures evidence-backed
[ ] Termux support level honest
[ ] Installation method + package/release set
[ ] Dependencies declared (tools references resolvable)
[ ] Binary names listed
[ ] Verification (binary + safe version flag)
[ ] Update method declared
[ ] Registry entry added (one YAML file)
[ ] cipherx registry validate → VALID
[ ] cargo test → green
[ ] Security review done
```

## What onboarding is NOT

- It does not make the tool installed (that is storage's business, §13).
- It does not make the tool installable (the installer ships in a later
  phase).
- It does not modify, bundle, or reimplement the upstream tool (§52).
