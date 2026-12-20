"""Check repository documentation and configuration from the repository root."""

import configparser
import posixpath
import re
import subprocess
from pathlib import Path

import yaml


def require(condition, message):
    if not condition:
        raise SystemExit(message)


paths = set(subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0"))
paths.discard("")
targets = paths | {str(p.as_posix()) for name in paths for p in Path(name).parents}
for name in sorted(paths):
    if not name.endswith((".md", ".yml", ".yaml", ".py")) and name not in {
        ".editorconfig", ".gitignore"
    }:
        continue
    data = Path(name).read_text(encoding="utf-8")
    require(data.endswith("\n") and not re.search(r"[ \t]+$", data, re.M),
            f"{name}: check final newline and trailing whitespace")
    if name.endswith(".md"):
        for link in re.findall(r"\]\(([^)#\s]+)", data):
            if re.match(r"\w+:", link):
                continue
            target = posixpath.normpath(posixpath.join(posixpath.dirname(name), link))
            require(target in targets, f"{name}: missing target {link}")
    if name.endswith((".yml", ".yaml")):
        config = yaml.safe_load(data)
        require(isinstance(config, dict), f"{name}: expected a YAML mapping")
        if name.startswith(".github/ISSUE_TEMPLATE/") and not name.endswith("/config.yml"):
            required = {item["id"] for item in config["body"]
                        if item.get("validations", {}).get("required") is True}
            expected = {"purpose", "scope", "requirements", "acceptance", "tests", "docs"}
            require(expected <= required, f"{name}: missing fields {expected - required}")

editor = configparser.ConfigParser()
editor.read_string("[global]\n" + Path(".editorconfig").read_text(encoding="utf-8"))
require(editor["*"]["charset"] == "utf-8", "Expected UTF-8")

for sample in [".env", "host.local.json", "private.key", "trace.log", "capture.pcap"]:
    result = subprocess.run(["git", "check-ignore", "-q", "--", sample])
    require(result.returncode == 0, f"Missing ignore rule for {sample}")

print("Repository checks passed.")
