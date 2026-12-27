param([string]$Into, [switch]$Install)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$mods = Join-Path $root 'mods'
$work = Join-Path $mods 'target\mods'
$tar = Join-Path $env:SystemRoot 'System32\tar.exe'

function Get-Pinned([string]$Name, [string]$Sha256, [string]$Address) {
    $place = Join-Path $mods "assistant\files\$Name"
    if (-not (Test-Path $place)) {
        New-Item -ItemType Directory -Force (Split-Path $place) | Out-Null
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest $Address -OutFile "$place.part" -UseBasicParsing
        Move-Item "$place.part" $place
    }
    if ((Get-FileHash $place -Algorithm SHA256).Hash -ne $Sha256) { throw "$place is not the pinned file. Delete it and try again." }
    $place
}

cargo build --release --locked --manifest-path (Join-Path $mods 'Cargo.toml')
if ($LASTEXITCODE) { throw 'The mods did not build.' }

if (Test-Path $work) { Remove-Item $work -Recurse -Force }
$licences = Join-Path $mods 'target\LICENCES.txt'
& (Join-Path $PSScriptRoot 'licences.ps1') -Manifest (Join-Path $mods 'Cargo.toml') -Into $licences
$list = foreach ($file in Get-ChildItem (Join-Path $mods '*\*\mod.json') | Where-Object FullName -NotLike '*\target\*') {
    $id = $file.Directory.Name
    $folder = Join-Path $work $id
    $about = Get-Content $file.FullName -Raw -Encoding utf8 | ConvertFrom-Json
    Copy-Item $file.Directory.FullName $folder -Recurse
    Copy-Item (Join-Path $mods "target\release\$($about.run)"), (Join-Path $file.Directory.Parent.FullName 'NOTICE.md'), (Join-Path $root 'LICENSE'), $licences $folder

    if ($id -eq 'assistant') {
        $models = New-Item -ItemType Directory (Join-Path $folder 'models')
        foreach ($line in Get-Content (Join-Path $mods 'assistant\files.txt')) {
            $name, $sha256, $address = $line -split ' '
            $pinned = Get-Pinned $name $sha256 $address
            if ($name -eq 'llama.zip') {
                & $tar -xf $pinned -C $models.FullName llama-server.exe llama-server-impl.dll llama-common.dll llama.dll mtmd.dll ggml.dll ggml-base.dll libomp.dll 'ggml-cpu-*.dll'
                if ($LASTEXITCODE) { throw 'llama.cpp was not unpacked.' }
            } else {
                $place = Join-Path $models.FullName $name
                New-Item -ItemType Directory -Force (Split-Path $place) | Out-Null
                Copy-Item $pinned $place
            }
        }
        & (Join-Path $folder $about.run) learn
        if ($LASTEXITCODE) { throw 'The assistant did not learn its examples.' }
    }

    if ($Into) {
        $zip = Join-Path $Into "$id.zip"
        & $tar -a -cf $zip -C $folder .
        if ($LASTEXITCODE) { throw "$id was not packed." }
        [ordered]@{ id = $id; name = $about.name; about = $about.about; icon = $about.icon; version = $about.version; size = (Get-Item $zip).Length }
    }
    if ($Install) {
        $next = Join-Path $env:LOCALAPPDATA "Slate\mods-next\$id"
        if (Test-Path $next) { Remove-Item $next -Recurse -Force }
        New-Item -ItemType Directory -Force (Split-Path $next) | Out-Null
        Copy-Item $folder $next -Recurse
        Write-Host "$id is put in place when Slate starts again"
    }
}
if ($Into) { [IO.File]::WriteAllText((Join-Path $Into 'mods.json'), (ConvertTo-Json @($list))) }
