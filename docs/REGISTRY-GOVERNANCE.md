# Registry Governance

How the CIPHERX registry is governed: who may add what, under which rules
(Phase 3 §49-§52).

## Principles

1. **Accuracy over catalog size.** A tool is added only when its metadata can
   be verified from authoritative upstream/project/package information.
2. **Preserve upstream identity.** CIPHERX never represents upstream tools as
   its own software. Provenance fields (`upstream_project`,
   `upstream_repository`, `maintained_by: upstream`) are mandatory in spirit
   and reviewed for every entry.
3. **No tool reimplementation.** The registry describes Nmap, FFUF, JADX, YARA
   and friends; it does not rewrite, clone unnecessarily, or emulate them.
4. **No fake support.** `termux: native` is only claimed when the tool really
   is native in Termux; otherwise `patched`, `source-build`, `limited`, or
   `unsupported` is used (§29).

## License policy (§50)

- Preserve the upstream license exactly (`license.spdx`, SPDX expressions).
- Preserve copyright notices and attribution.
- Record the review date in `provenance.record_reviewed`.
- Never guess: unresolved licensing is declared via
  `license.status: unknown` and flagged `LICENSE_REVIEW_REQUIRED`.
- Do not bundle incompatible software blindly; license compatibility is
  checked before an installation method ships.

## Third-party notices (§51)

`third-party-notices/` is reserved for generated/maintained attribution
records. Phase 3 contains metadata only — no software is bundled — so the
directory intentionally holds no tool notices yet. Notices will be generated
when actual bundling/integration happens, never before.

## Contribution rules

1. Every tool addition is a reviewed change: one file per tool, plus
   `cargo test` green and `cipherx registry validate` clean.
2. The 14-category model is frozen; new categories require a schema-version
   discussion, not a drive-by edit.
3. Metadata changes that could affect safety (`root`, `security`,
   `execution`, `installation.method`) get explicit review.
4. Unsupported schema versions are rejected by the loader — schema evolution
   is a migration, not an edit.

## Prohibited

- Pointing at mirrors not approved by registry policy (§9: official sources
  only, https only).
- Fabricated checksums, versions, or support claims.
- Executable content of any kind inside registry files.
- Mutable installation state (`installed: true`) in registry metadata (§13).
