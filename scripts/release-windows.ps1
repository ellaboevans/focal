# Builds Focal-Setup.exe, the Windows download: a per-user installer made
# with Inno Setup 6 from packaging\windows\focal.iss. The result goes in
# dist\, with its SHA-256. See docs/releasing.md ("Windows").
#
#   powershell -ExecutionPolicy Bypass -File scripts\release-windows.ps1
#
# The beta is not code-signed, so Windows SmartScreen warns on first run
# (ADR-025).
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

# The version, from [workspace.package] in Cargo.toml.
$match = Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $match) { throw 'No version in Cargo.toml.' }
$version = $match.Matches[0].Groups[1].Value

# Inno Setup's compiler: on the PATH, or where its installer puts it
# (for everyone, or for this user only).
$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) {
    throw 'Inno Setup 6 is not installed. Install it with: winget install JRSoftware.InnoSetup'
}

# Cargo: on the PATH, or where rustup puts it.
$cargo = (Get-Command cargo.exe -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe" }
if (-not (Test-Path $cargo)) { throw 'Cargo is not installed: see https://rustup.rs' }

# WinSparkle, the updater (ADR-036): the pinned release, checked against
# its SHA-256, into target\winsparkle\<version>. Focal loads the 64-bit
# WinSparkle.dll from its own folder.
$wsVersion = '0.9.4'
$wsSha256 = '6037df37fc263bd1650a1c4949681a9d40ffe991d01f35892a406cb5d103c976'
$wsDir = "target\winsparkle\$wsVersion"
if (-not (Test-Path "$wsDir\WinSparkle.dll")) {
    Write-Host "Downloading WinSparkle $wsVersion..."
    $zip = Join-Path ([System.IO.Path]::GetTempPath()) "WinSparkle-$wsVersion.zip"
    Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/vslavik/winsparkle/releases/download/v$wsVersion/WinSparkle-$wsVersion.zip" -OutFile $zip
    $actual = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    if ($actual -ne $wsSha256) { Remove-Item $zip; throw "WinSparkle $wsVersion has the wrong SHA-256 ($actual); not using it." }
    $unpacked = Join-Path ([System.IO.Path]::GetTempPath()) "WinSparkle-$wsVersion"
    if (Test-Path $unpacked) { Remove-Item -Recurse -Force $unpacked }
    Expand-Archive -Path $zip -DestinationPath $unpacked
    New-Item -ItemType Directory -Force -Path $wsDir | Out-Null
    Copy-Item "$unpacked\WinSparkle-$wsVersion\x64\Release\WinSparkle.dll" "$wsDir\WinSparkle.dll"
    Copy-Item "$unpacked\WinSparkle-$wsVersion\COPYING" "$wsDir\COPYING.txt"
    Remove-Item -Recurse -Force $unpacked, $zip
}

Write-Host "Building Focal $version..."
& $cargo build --release --locked
if ($LASTEXITCODE) { throw 'The build failed.' }

& $iscc /Q "/DAppVersion=$version" "/DWinSparkle=..\..\$wsDir" packaging\windows\focal.iss
if ($LASTEXITCODE) { throw 'Inno Setup failed.' }

$setup = 'dist\Focal-Setup.exe'
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
# The same form as shasum: "<hash>  <file>".
Set-Content -Path "$setup.sha256" -Value "$hash  Focal-Setup.exe" -Encoding ascii -NoNewline
Write-Host "Focal $version is ready: $setup (SHA-256 in $setup.sha256)."
Write-Host "Publish it with the Mac download:"
Write-Host "  gh release upload v$version $setup $setup.sha256"
Write-Host "Then, on the Mac, scripts/add-to-appcast.py $version signs it and offers it to every Focal."

