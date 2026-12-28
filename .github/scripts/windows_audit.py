"""Windows-only audit policy. Never alter the lockfile or global audit config."""
import json
import os
import re
import subprocess
import sys

TARGET = "x86_64-pc-windows-msvc"
ADVISORY = "RUSTSEC-2026-0724"


def packages(output):
    names = set()
    for line in output.splitlines():
        match = re.match(r"^([a-zA-Z0-9_-]+) v[0-9]", line.strip())
        if not match:
            raise ValueError("Unexpected cargo tree output")
        names.add(match[1])
    if not {"subloader", "eframe", "reqwest", "rfd"} <= names:
        raise ValueError("Missing expected application dependencies")
    return names


def tree(target):
    command = ["cargo", "tree", "--workspace", "--locked",
               "--edges", "normal,build,dev", "--prefix", "none",
               "--format", "{p}", "--color", "never"]
    if target:
        command.extend(["--target", target])
    return packages(subprocess.check_output(command, encoding="utf-8"))


def audit():
    command = ["cargo", "audit", "--file", "Cargo.lock"]
    result = subprocess.run(command)
    if result.returncode != 1:
        return result.returncode
    report = subprocess.run(command + ["--json", "--no-fetch"],
                            stdout=subprocess.PIPE, encoding="utf-8")
    if report.returncode != 1:
        return 1
    try:
        issues = json.loads(report.stdout)["vulnerabilities"]["list"]
        if (len(issues) != 1 or issues[0]["advisory"]["id"] != ADVISORY
                or issues[0]["package"]["name"] != "zbus"):
            return 1
    except (ValueError, KeyError, TypeError, IndexError):
        return 1
    host = subprocess.check_output(["rustc", "-vV"], encoding="utf-8").splitlines()
    if (sys.platform != "win32" or "host: " + TARGET not in host
            or os.environ.get("CARGO_BUILD_TARGET", TARGET) != TARGET):
        return 1
    # Require positive evidence that zbus is present in the cross-platform
    # graph but absent from this native Windows build, tests and build scripts.
    if "zbus" in tree(None) or "zbus" in tree(TARGET) or "zbus" not in tree("all"):
        return 1
    print(f"::warning::{ADVISORY} applies to a non-Windows dependency. "
          "Keep Unix releases blocked until patched.", flush=True)
    return subprocess.run(command + ["--no-fetch", "--ignore", ADVISORY]).returncode


if __name__ == "__main__":
    sys.exit(audit())
