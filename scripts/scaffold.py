import os
import subprocess

crates = [
    ("cli", "--bin"),
    ("core", "--lib"),
    ("registry", "--lib"),
    ("installer", "--lib"),
    ("launcher", "--lib"),
    ("updater", "--lib"),
    ("doctor", "--lib"),
    ("compatibility", "--lib"),
    ("storage", "--lib"),
    ("labs", "--lib"),
    ("reports", "--lib"),
    ("ai", "--lib"),
]

os.makedirs("crates", exist_ok=True)

for name, kind in crates:
    path = os.path.join("crates", name)
    if not os.path.exists(path):
        subprocess.run(["cargo", "new", kind, path], check=True)

print("Scaffolded crates successfully.")
