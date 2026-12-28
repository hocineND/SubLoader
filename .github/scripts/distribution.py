"""Package Windows CI outputs and promote only the exact reviewed files."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib

OUT = Path("dist/review")
PORTABLE = "subloader.exe"
SETUP = "SubLoader-Setup-x64.exe"
FILES = (PORTABLE, SETUP, "Cargo.lock", "BUILD.txt")
CHECKSUMS = "SHA256SUMS.txt"
MAX_EXE = 128 * 1024 * 1024
NUMBER = r"(?:0|[1-9][0-9]*)"
VERSION = rf"{NUMBER}\.{NUMBER}\.{NUMBER}"
SHA = r"[0-9a-f]{40}"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def output(*args):
    return subprocess.check_output(args, encoding="utf-8").strip()


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def manifest(folder):
    for name in FILES:
        path = folder / name
        require(path.is_file() and not path.is_symlink() and path.stat().st_size,
                f"Missing or invalid {name}")
        if name in (PORTABLE, SETUP):
            require(path.stat().st_size <= MAX_EXE, f"{name} exceeds the update limit")
    return "".join(f"{checksum(folder / name)}  {name}\n" for name in FILES).encode("ascii")


def package():
    version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    require(re.fullmatch(VERSION, version), "Invalid package version")
    OUT.mkdir(parents=True, exist_ok=False)
    shutil.copyfile(Path("target/release") / PORTABLE, OUT / PORTABLE)
    shutil.copyfile(f"dist/SubLoader-v{version}-Setup-x64.exe", OUT / SETUP)
    shutil.copyfile("Cargo.lock", OUT / "Cargo.lock")
    build = (f"Commit: {os.environ['GITHUB_SHA']}\nRun: {os.environ['GITHUB_RUN_ID']}\n"
             f"Version: {version}\n{output('rustc', '-vV')}\n{output('cargo', '--version')}\n")
    (OUT / "BUILD.txt").write_bytes(build.encode("utf-8"))
    (OUT / CHECKSUMS).write_bytes(manifest(OUT))


def field(text, key, pattern):
    lines = [s for s in text.splitlines() if s.startswith(key + ":")]
    require(len(lines) == 1, f"Expected one {key} entry")
    value = lines[0].split(":", 1)[1].strip()
    require(re.fullmatch(pattern, value), f"Invalid {key}")
    return value


def review(tag, version, commit, record):
    require(re.fullmatch(SHA, commit) and re.fullmatch(VERSION, version), "Invalid source")
    field(record, "Approval", "approved")
    require(field(record, "Commit", SHA) == commit, "Review is for a different commit")
    run = field(record, "Run", r"[1-9][0-9]*")
    digest = field(record, "Manifest-SHA256", r"[0-9a-f]{64}")
    development = tag == f"dev-{run}-{commit}"
    require(development or tag == f"v{version}", "Tag does not match approved build")
    return run, digest, development or version.startswith("0.")


def check_run(info, repo, commit, run):
    require(str(info["id"]) == run and info["head_sha"] == commit
            and info["repository"]["full_name"] == repo
            and info["head_repository"]["full_name"] == repo
            and info["head_branch"] == "main" and info["status"] == "completed"
            and info["conclusion"] == "success" and info["event"] in ("push", "workflow_dispatch")
            and info["path"] == ".github/workflows/ci.yml", "Not a successful main CI run")


def check_files(folder, digest, commit, run, version):
    require({p.name for p in folder.iterdir()} == set(FILES) | {CHECKSUMS},
            "Unexpected review artifact contents")
    sums = folder / CHECKSUMS
    require(not sums.is_symlink() and sums.is_file() and checksum(sums) == digest,
            "Checksum file differs from the approved copy")
    require(sums.read_bytes() == manifest(folder), "Review artifact has changed")
    build = (folder / "BUILD.txt").read_text(encoding="utf-8")
    require(field(build, "Commit", SHA) == commit and field(build, "Run", r"[1-9][0-9]*") == run
            and field(build, "Version", VERSION) == version
            and field(build, "host", "x86_64-pc-windows-msvc"), "Incorrect build identity")


def verify():
    tag = os.environ["GITHUB_REF_NAME"]
    repo = os.environ["GITHUB_REPOSITORY"]
    require(re.fullmatch(rf"v{VERSION}|dev-[1-9][0-9]*-{SHA}", tag), "Invalid release tag")
    ref = "refs/tags/" + tag
    commit = output("git", "rev-parse", "--verify", ref + "^{commit}")
    tag_object = output("git", "rev-parse", "--verify", ref)
    require(commit == os.environ["GITHUB_SHA"], "Tag moved")
    subprocess.run(["git", "merge-base", "--is-ancestor", commit, "HEAD"], check=True)
    version = tomllib.loads(output("git", "show", f"{commit}:Cargo.toml"))["package"]["version"]
    record = Path(f"docs/release-clearance-{tag}.md").read_text(encoding="utf-8")
    run, digest, prerelease = review(tag, version, commit, record)
    notes = Path(f"docs/release-{tag}.md")
    require(notes.is_file() and not notes.is_symlink() and notes.read_text(encoding="utf-8").strip(),
            "Missing release notes")
    info = json.loads(output("gh", "api", f"repos/{repo}/actions/runs/{run}"))
    check_run(info, repo, commit, run)
    OUT.mkdir(parents=True, exist_ok=False)
    subprocess.run(["gh", "run", "download", run, "--repo", repo, "--name", "SubLoader-Windows-x64",
                    "--dir", str(OUT)], check=True)
    check_files(OUT, digest, commit, run, version)
    shutil.copyfile(notes, OUT / "notes.md")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as outputs:
        print(f"prerelease={str(prerelease).lower()}", file=outputs)
        print(f"tag_object={tag_object}", file=outputs)
        print(f"bundle=approved-{os.environ['GITHUB_RUN_ATTEMPT']}", file=outputs)


if __name__ == "__main__":
    {"package": package, "verify": verify}[sys.argv[1]]()
