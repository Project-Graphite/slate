param([string]$Version)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$known = [regex]::Match((Get-Content (Join-Path $root 'agent\Cargo.toml') -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
if ($Version -and $Version -ne $known) { throw "The tag says $Version, but agent\Cargo.toml says $known." }

$missing = 'ANDROID_KEYSTORE_PASSWORD', 'ANDROID_KEY_ALIAS', 'ANDROID_KEY_PASSWORD' |
    Where-Object { -not [Environment]::GetEnvironmentVariable($_) }
if (-not $env:ANDROID_KEYSTORE_PATH -and -not $env:ANDROID_KEYSTORE_BASE64) {
    $missing = @('ANDROID_KEYSTORE_PATH or ANDROID_KEYSTORE_BASE64') + $missing
}
if ($missing) { throw "Slate.apk cannot be signed. Set $($missing -join ', ')." }

$inno = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $inno) { throw 'Install Inno Setup 6 first: winget install JRSoftware.InnoSetup' }

$dist = Join-Path $root 'dist'
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory $dist | Out-Null

Push-Location $root
try {
    cargo build --release --locked --manifest-path agent\Cargo.toml
    if ($LASTEXITCODE) { throw 'The agent did not build.' }
    & (Join-Path $PSScriptRoot 'licences.ps1') -Manifest agent\Cargo.toml -Into (Join-Path $root 'agent\target\LICENCES.txt')
} finally { Pop-Location }

$written = $null
if (-not $env:ANDROID_KEYSTORE_PATH) {
    $written = Join-Path ([IO.Path]::GetTempPath()) "slate-$([guid]::NewGuid()).keystore"
    [IO.File]::WriteAllBytes($written, [Convert]::FromBase64String($env:ANDROID_KEYSTORE_BASE64))
    $env:ANDROID_KEYSTORE_PATH = $written
}
Push-Location (Join-Path $root 'android')
try {
    .\gradlew.bat --no-daemon "-PversionName=$known" assembleRelease
    if ($LASTEXITCODE) { throw 'The Android app did not build.' }
} finally {
    Pop-Location
    if ($written) {
        Remove-Item $written
        $env:ANDROID_KEYSTORE_PATH = $null
    }
}

Copy-Item (Join-Path $root 'agent\target\release\Slate.exe') $dist
Copy-Item (Join-Path $root 'android\app\build\outputs\apk\release\app-release.apk') (Join-Path $dist 'Slate.apk')
& (Join-Path $PSScriptRoot 'mods.ps1') -Into $dist
& $inno /Qp "/DVersion=$known" "/DProgram=$(Join-Path $dist 'Slate.exe')" "/DPackage=$(Join-Path $dist 'Slate.apk')" "/O$dist" (Join-Path $PSScriptRoot 'setup.iss')
if ($LASTEXITCODE) { throw 'The setup file was not made.' }

$sums = Get-ChildItem $dist -File | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS.txt'), ($sums -join "`n") + "`n")
