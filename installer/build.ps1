$ErrorActionPreference = 'Stop'
if (-not (Test-Path target/release/subloader.exe)) { throw 'Build the release executable first' }
$compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (-not (Test-Path $compiler)) { throw 'Inno Setup 6 not found. Install from https://jrsoftware.org/isinfo.php' }
& $compiler installer\SubLoader.iss
if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed' }
$setup = 'dist/SubLoader-v1.0.0-Setup-x64.exe'
if (-not (Test-Path $setup)) { throw 'Installer missing' }
