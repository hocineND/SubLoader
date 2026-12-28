"""Exercise the locally built Inno installer on an ephemeral GitHub Windows runner."""
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(paths):
    for path, expected in paths.items():
        if digest(path) != expected:
            raise RuntimeError(f"Unexpected change to {path.name}")


def main():
    if (os.name != "nt" or os.getenv("GITHUB_ACTIONS") != "true"
            or os.getenv("RUNNER_ENVIRONMENT") != "github-hosted"):
        raise RuntimeError("Requires a disposable GitHub-hosted Windows runner")

    setup = Path("dist/review/SubLoader-Setup-x64.exe").resolve(strict=True)
    expected = digest(Path("target/release/subloader.exe"))
    config = Path(os.environ["APPDATA"]) / "SubLoader"
    config.mkdir(exist_ok=True)  # The anonymous download check creates updates here.
    if any((config / name).exists() for name in ("settings.json", "downloads.json")):
        raise RuntimeError("Expected a fresh profile")
    with tempfile.TemporaryDirectory(dir=os.environ["RUNNER_TEMP"]) as folder:
        root = Path(folder)
        install = root / "Install with spaces"
        app = install / "subloader.exe"
        sample = root / "Show.de.srt"
        sample.write_text("1\n00:00:00,000 --> 00:00:01,000\nHallo\n", encoding="utf-8")
        settings = config / "settings.json"
        settings.write_text('{"language":"DE,AR","online":false}', encoding="utf-8")
        history = config / "downloads.json"
        history.write_text("[]", encoding="utf-8")
        preserved = {path: digest(path) for path in (settings, history, sample)}
        flags = ["/VERYSILENT", "/NORESTART", "/SUPPRESSMSGBOXES"]
        for phase in ("Install", "Reinstall"):
            subprocess.run([setup, *flags, f"/DIR={install}", "/NOICONS"],
                           check=True, timeout=120)
            verify({**preserved, app: expected})
            print(f"{phase} verified installed executable and retained data")
            if phase == "Install":
                # A second successful hash comparison must prove replacement.
                app.write_bytes(b"placeholder for the previous installation")
        uninstaller, = install.glob("unins*.exe")
        subprocess.run([uninstaller, *flags], check=True, timeout=120)
        if app.exists():
            raise RuntimeError("Uninstall left the application executable behind")
        verify(preserved)
        print("Uninstall removed the executable and retained settings, history and sample")


if __name__ == "__main__":
    main()
