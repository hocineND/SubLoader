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


def check_update(setup, app, root, settings):
    # Watch process creation before starting Setup. A runner without desktop
    # graphics can exit before a Get-Process snapshot sees the new executable.
    # Use a separate offline profile so UI state cannot affect the preservation test.
    profile = root / "offline-profile"
    (profile / "SubLoader").mkdir(parents=True)
    (profile / "SubLoader" / "settings.json").write_bytes(settings.read_bytes())
    script = r"""
$ErrorActionPreference = 'Stop'
$query = "SELECT * FROM Win32_ProcessStartTrace WHERE ProcessName='subloader.exe'"
Register-CimIndicationEvent -Query $query -SourceIdentifier UpdateLaunch
try {
    $flags = '/SILENT /SP- /NORESTART /NOCLOSEAPPLICATIONS /SUBLOADERUPDATE=1 /SUPPRESSMSGBOXES'
    $setup = Start-Process -FilePath $env:TEST_SETUP -ArgumentList $flags -PassThru
    if (!$setup.WaitForExit(120000) -or $setup.ExitCode -ne 0) { throw 'Update failed' }
    $launch = Wait-Event -SourceIdentifier UpdateLaunch -Timeout 15
    if (!$launch) { throw 'The updater did not restart SubLoader' }
    $childId = $launch.SourceEventArgs.NewEvent.ProcessID
    $app = Get-Process -Id $childId -ErrorAction SilentlyContinue
    if ($app -and !$app.HasExited) {
        if ($app.Path -ne $env:TEST_APP) { throw 'Unexpected restart path' }
        for ($i = 0; $i -lt 100 -and !$app.HasExited; $i++) {
            $app.Refresh()
            if ($app.MainWindowHandle -ne 0 -and $app.CloseMainWindow()) { break }
            Start-Sleep -Milliseconds 100
        }
        if (!$app.WaitForExit(5000)) {
            # A headless runner might never create a main window. Only clean up
            # the process we observed starting from our temporary install path.
            Write-Host 'Closing the isolated test process on a headless runner.'
            $app.Kill()
            if (!$app.WaitForExit(5000)) { throw 'Restarted SubLoader did not close' }
        }
    } else {
        Write-Host 'Process creation verified. No persistent desktop window on this runner.'
    }
    if (@(Get-Event -SourceIdentifier UpdateLaunch).Count -ne 1) { throw 'Duplicate relaunch' }
} finally {
    Unregister-Event -SourceIdentifier UpdateLaunch
}
"""
    env = dict(os.environ, APPDATA=str(profile), TEST_SETUP=str(setup), TEST_APP=str(app))
    subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", script],
                   env=env, check=True, timeout=180)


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
        settings.write_text('{"language":"DE,AR","online":false,"check_updates_on_startup":false}',
                            encoding="utf-8")
        history = config / "downloads.json"
        history.write_text("[]", encoding="utf-8")
        preserved = {path: digest(path) for path in (settings, history, sample)}
        flags = ["/VERYSILENT", "/NORESTART", "/SUPPRESSMSGBOXES"]
        for phase in ("Install", "Reinstall"):
            log = root / f"{phase}.log"
            subprocess.run([setup, *flags, f"/DIR={install}", "/NOICONS", f"/LOG={log}"],
                           check=True, timeout=120)
            if b"-- Run entry --" in log.read_bytes():
                raise RuntimeError(f"{phase} unexpectedly launched a program")
            verify({**preserved, app: expected})
            print(f"{phase} verified installed executable and retained data")
            # The next successful hash comparison must prove replacement.
            app.write_bytes(b"placeholder for the previous installation")
        check_update(setup, app, root, settings)
        verify({**preserved, app: expected})
        print("Update reused the previous location, replaced the executable and relaunched it")
        uninstaller, = install.glob("unins*.exe")
        subprocess.run([uninstaller, *flags], check=True, timeout=120)
        if app.exists():
            raise RuntimeError("Uninstall left the application executable behind")
        verify(preserved)
        print("Uninstall removed the executable and retained settings, history and sample")


if __name__ == "__main__":
    main()
