param([Parameter(Mandatory)][string]$Manifest, [Parameter(Mandatory)][string]$Into)

$ErrorActionPreference = 'Stop'
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$sources = Get-ChildItem (Join-Path $cargo 'registry\src') -Directory

$libraries = cargo tree --workspace --locked --manifest-path $Manifest --target x86_64-pc-windows-msvc --edges normal --prefix none --no-dedupe --format '{p}|{l}'
if ($LASTEXITCODE) { throw "The libraries of $Manifest cannot be listed." }

$texts = [ordered]@{}
foreach ($library in $libraries | Where-Object { $_ -and $_ -notmatch '\((proc-macro\) \()?[A-Z]:\\' } | Sort-Object -Unique) {
    $package, $licence = $library -split '\|'
    $name, $version, $null = $package -split ' '
    $title = "$name $($version.TrimStart('v')), $licence"
    $found = $sources | ForEach-Object { Join-Path $_.FullName "$name-$($version.TrimStart('v'))" } | Where-Object { Test-Path $_ } | Select-Object -First 1
    $files = if ($found) { Get-ChildItem $found -File | Where-Object Name -Match '^(licen[cs]e|copying|copyright|notice)' }
    if (-not $files) {
        $texts[''] += @($title)
        continue
    }
    foreach ($file in $files) { $texts[[IO.File]::ReadAllText($file.FullName).Trim()] += @($title) }
}
$parts = foreach ($text in $texts.Keys) { "$(($texts[$text] | Sort-Object -Unique) -join "`r`n")`r`n`r`n$text" }
[IO.File]::WriteAllText($Into, ($parts -join "`r`n`r`n$('-' * 78)`r`n`r`n"))
