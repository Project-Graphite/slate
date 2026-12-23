param([switch]$NoStart)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$folder = Join-Path $env:LOCALAPPDATA 'Programs\Slate'
$target = Join-Path $folder 'Slate.exe'

Push-Location $root
try {
    cargo build --release --locked --manifest-path agent\Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
} finally { Pop-Location }

$running = Get-Process Slate -ErrorAction SilentlyContinue | Where-Object Path -eq $target
if ($running) {
    $running | Stop-Process
    $running | Wait-Process -Timeout 10
}

New-Item -ItemType Directory -Force $folder | Out-Null
for ($try = 1; ; $try++) {
    try {
        Copy-Item (Join-Path $root 'agent\target\release\Slate.exe') $target -Force -ErrorAction Stop
        break
    } catch [System.IO.IOException] {
        if ($try -eq 20) { throw }
        Start-Sleep -Milliseconds 250
    }
}

$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Slate.lnk'))
$shortcut.TargetPath = $target
$shortcut.Description = 'Your PC on a phone or tablet'
$shortcut.Save()

Write-Host "Installed $target"
if (-not $NoStart) { Start-Process $target -WorkingDirectory $folder }
