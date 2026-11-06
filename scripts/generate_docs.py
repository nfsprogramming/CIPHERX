import os

docs_dir = "docs"
os.makedirs(docs_dir, exist_ok=True)

files = [
    "ARCHITECTURE.md",
    "SYSTEM-DESIGN.md",
    "MODULE-DESIGN.md",
    "TOOL-INTEGRATION-SPEC.md",
    "REGISTRY-SPEC.md",
    "COMPATIBILITY-SPEC.md",
    "INSTALLER-SPEC.md",
    "LAUNCHER-SPEC.md",
    "UPDATER-SPEC.md",
    "DOCTOR-SPEC.md",
    "CLI-SPEC.md",
    "TUI-SPEC.md",
    "STORAGE-SPEC.md",
    "AI-SPEC.md",
    "LAB-SPEC.md",
    "SECURITY-MODEL.md",
    "LICENSE-POLICY.md",
    "TESTING-STRATEGY.md",
    "ROADMAP.md"
]

for file_name in files:
    with open(os.path.join(docs_dir, file_name), "w") as f:
        f.write(f"# {file_name.replace('.md', '').replace('-', ' ').title()}\n\n")
        f.write("This document is part of the CIPHERX Phase 0 Technical Blueprint.\n")
        f.write("Please refer to the comprehensive Phase 0 Blueprint provided in the main system documentation for full architectural details.\n")

print("Generated doc files successfully.")
