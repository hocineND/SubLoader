$ErrorActionPreference = 'Stop'
if (-not (Test-Path target/release/subloader.exe)) { throw 'Build the release executable first' }
$compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (-not (Test-Path $compiler)) { throw 'Inno Setup 6 not found. Install from https://jrsoftware.org/isinfo.php' }
$metadata = cargo metadata --format-version 1 --no-deps --locked
if ($LASTEXITCODE -ne 0) { throw 'Cannot read the Cargo package version' }
$version = (($metadata | ConvertFrom-Json).packages | Where-Object { $_.name -eq 'subloader' }).version
if ($version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Expected a numeric SubLoader version' }
& $compiler "/DAppVersion=$version" installer\SubLoader.iss
if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed' }
$setup = "dist/SubLoader-v$version-Setup-x64.exe"
if (-not (Test-Path $setup)) { throw 'Installer missing' }
