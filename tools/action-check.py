#!/usr/bin/env python3
"""Verify action inventory and binding syntax. No window is opened."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess
import tempfile

cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument("--ghostty", default="ghostty")
cli.add_argument("--hioke", default="hioke")
args = cli.parse_args()
reference = subprocess.check_output([args.ghostty, "+list-actions"], text=True).splitlines()
table = (Path(__file__).resolve().parents[1] / "docs/actions.md").read_text()
rows = [[field.strip().strip(chr(96)) for field in line.split("|")[1:-1]]
        for line in table.splitlines() if line.startswith("| " + chr(96))]
assert all(len(row) == 4 for row in rows)
names = [row[0] for row in rows]
assert len(names) == len(set(names)) == len(reference), (len(names), len(reference))
assert set(names) == set(reference), set(names) ^ set(reference)
counts = Counter(row[2] for row in rows)
assert set(counts) <= {"Mapped", "Partial", "Platform", "Excluded"}
commands = [row[1] for row in rows if row[1] != "—"]
with tempfile.TemporaryDirectory() as temp:
    config = Path(temp) / "bindings.toml"
    bindings = [f'"f{i}" = {json.dumps(value)}' for i, value in enumerate(commands, 1)]
    config.write_text("\n".join(["[bindings]", *bindings, "[key_tables.demo]", 'a = "leave"']))
    subprocess.run([args.hioke, "--config", config, "--check-config"], check=True)
print(len(reference), "reference actions,", len(commands), "binding examples,", dict(counts))
