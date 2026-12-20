"""저장소 루트에서 문서와 설정을 검사합니다."""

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
            f"{name}: 파일 끝 줄바꿈과 줄 끝 공백을 확인하세요")
    if name.endswith(".md"):
        for link in re.findall(r"\]\(([^)#\s]+)", data):
            if re.match(r"\w+:", link):
                continue
            target = posixpath.normpath(posixpath.join(posixpath.dirname(name), link))
            require(target in targets, f"{name}: 링크 대상 없음 {link}")
    if name.endswith((".yml", ".yaml")):
        config = yaml.safe_load(data)
        require(isinstance(config, dict), f"{name}: YAML 매핑이 필요합니다")
        if name.startswith(".github/ISSUE_TEMPLATE/") and not name.endswith("/config.yml"):
            required = {item["id"] for item in config["body"]
                        if item.get("validations", {}).get("required") is True}
            expected = {"purpose", "scope", "requirements", "acceptance", "tests", "docs"}
            require(expected <= required, f"{name}: 누락된 필수 항목 {expected - required}")

editor = configparser.ConfigParser()
editor.read_string("[global]\n" + Path(".editorconfig").read_text(encoding="utf-8"))
require(editor["*"]["charset"] == "utf-8", "UTF-8 설정이 필요합니다")

for sample in [".env", "host.local.json", "private.key", "trace.log", "capture.pcap"]:
    result = subprocess.run(["git", "check-ignore", "-q", "--", sample])
    require(result.returncode == 0, f"무시 규칙 누락 {sample}")

print("저장소 검사를 통과했습니다.")
