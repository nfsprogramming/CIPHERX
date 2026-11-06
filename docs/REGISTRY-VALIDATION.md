# Registry Validation

What `cipherx registry validate` checks, and how failures behave
(Phase 3 §30-§31, §44-§45).

## Usage

```bash
cipherx registry validate
cipherx --json registry validate
```

Exit codes: `0` when the registry is valid (warnings allowed), `1` when any
error-severity issue exists. The JSON envelope includes the full issue list.

## Fail-closed loading (§34)

The registry loader parses the manifest, verifies the schema version, parses
the category file, parses every tool file, then runs semantic validation. Any
parse error or error-severity issue aborts loading with a clear message —
CIPHERX never continues with silently incomplete metadata.

## Checks

| Code | Severity | Meaning |
|------|----------|---------|
| `SCHEMA_VERSION_UNSUPPORTED` | ERROR | Manifest declares a schema version this build cannot read (§32). |
| `LOAD_FAILED` | ERROR | Malformed YAML or unreadable structure. |
| `ID_INVALID` / duplicate IDs | ERROR | Tool ID violates the §6 rules or is not unique. |
| `NAME_MISSING` / `DESCRIPTION_MISSING` | ERROR | Required descriptive fields absent. |
| `CATEGORY_MISSING` / `CATEGORY_UNKNOWN` | ERROR | Category missing or outside the frozen 14-category set (§12). |
| `LICENSE_MISSING` | ERROR | Neither `spdx` nor `status` declared (§10). |
| `LICENSE_REVIEW_REQUIRED` | WARNING | License declared but without a verified SPDX identifier. |
| `LICENSE_FORMAT` | ERROR | SPDX expression malformed (format check, not a SPDX database lookup). |
| `URL_INVALID` | ERROR | URL uses non-https scheme or contains whitespace (§9). |
| `ROOT_CONDITION_MISSING` | ERROR | `root: conditional` without a documented condition (§17). |
| `INSTALL_PACKAGE_MISSING` | ERROR | `method: termux-package` without `package` (§19). |
| `EXECUTION_EMPTY` | ERROR | Installable tool declares no binaries (§21). |
| `BINARY_INVALID` | ERROR | Binary name outside `[a-z0-9._-]` or leading dot. |
| `EXECUTION_ARG_INVALID` | ERROR | Static execution argument contains shell metacharacters (§21, §44). |
| `VERSION_FLAG_INVALID` | ERROR | Verification flag is not a single safe flag (§23). |
| `VERIFICATION_BINARY_UNKNOWN` | WARNING | Verification binary not listed in `execution.binaries`. |
| `INTEGRITY_ALGORITHM` | ERROR | Integrity algorithm other than `sha256` (§24). |
| `CHECKSUM_FORMAT` | ERROR | Checksum present but not a 64-hex digest. |
| `ALIAS_INVALID` / `ALIAS_DUPLICATE` | ERROR | Alias charset violation or cross-tool collision (§25). |
| `DEP_MISSING` | ERROR | Dependency references a tool not in the registry (§45). |
| `DEP_SELF_REFERENCE` | ERROR | Tool depends on itself (§45). |
| `DEP_CYCLE` | ERROR | Circular dependency detected (§45). |
| `REVIEW_DATE_FORMAT` | WARNING | `record_reviewed` is not a `YYYY-MM-DD` date. |

Additionally, unknown YAML fields are rejected at parse time
(`deny_unknown_fields`), which covers the "unknown schema fields" class of
malformed metadata.

## Security testing (§44)

The test suites feed malicious registry data through the same models: tool
IDs containing `../` and shell syntax, unsafe binary names, shell strings in
execution metadata, duplicate IDs/aliases, dependency cycles and missing
references, malformed YAML, unknown fields, and unsupported schema versions.
The loader and validator reject all of them; nothing executes registry
content.

## Design note

Validation is intentionally mechanical and deterministic. There is no opaque
scoring and no AI involvement anywhere in the validation path.
