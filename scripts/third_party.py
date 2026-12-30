"""Writes THIRD_PARTY.md: every crate built into the Windows binary and its licence."""
import json
import subprocess

meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"]))
used = {node["id"] for node in meta["resolve"]["nodes"]}
rows = sorted({(p["name"], p["version"], p.get("license") or "see crate", p.get("repository") or "")
               for p in meta["packages"] if p["id"] in used and p["name"] != "sens-finder"})
with open("THIRD_PARTY.md", "w", encoding="utf-8", newline="\n") as out:
    out.write("# Third-party components\n\nRust crates used to build Sens Finder, with their declared licences.\n"
              "Full licence texts are in each crate's source.\n\n| Crate | Version | Licence | Source |\n|---|---|---|---|\n")
    for name, version, licence, repo in rows:
        out.write(f"| {name} | {version} | {licence} | {repo} |\n")
print(len(rows), "crates")
