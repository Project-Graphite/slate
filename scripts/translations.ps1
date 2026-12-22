param([string]$Missing)
$root = Split-Path $PSScriptRoot
$sources = Get-ChildItem "$root\android\app\src\main\java", "$root\agent\src" -Recurse -Include *.kt, *.js, *.rs |
    Where-Object { $_.Name -notlike 'tests*' -and $_.Name -ne 'serve.rs' }
$texts = foreach ($file in $sources) {
    $code = [IO.File]::ReadAllText($file.FullName) -replace '(?s)#\[cfg\(test\)\].*$', ''
    foreach ($literal in [regex]::Matches($code, '"(?:\\.|[^"\\\r\n])*"|`(?:\\.|[^`\\])*`')) {
        $text = $literal.Value.Substring(1, $literal.Value.Length - 2)
        $holes = switch ($file.Extension) {
            '.rs' { '(?<!\{)\{[A-Za-z_0-9.]*(?::[^{}]*)?\}(?!\})' }
            '.kt' { '\$\{(?:[^{}]|\{[^{}]*\})*\}|\$[A-Za-z_]\w*' }
            default { '\$\{(?:[^{}]|\{[^{}]*\})*\}' }
        }
        $found = [regex]::Matches($text, $holes)
        for ($index = $found.Count - 1; $index -ge 0; $index--) {
            $text = $text.Remove($found[$index].Index, $found[$index].Length).Insert($found[$index].Index, "{$index}")
        }
        $text = $text.Replace('\"', '"').Replace("\'", "'")
        if ($text -cmatch '^(\{\d\} )?[A-Z][a-z''’]*([ ,.:?]|$)' -and $text -cnotmatch '^(GET|POST|PUT|HTTP|Bearer|Content)\b|\\|::|^[A-Z][a-z]+\.[a-z]') { $text }
    }
}
$texts = $texts | Sort-Object -Unique -CaseSensitive
if (-not $Missing) { return $texts }
$known = (Get-Content "$root\android\app\src\main\assets\lang\$Missing.json" -Raw -Encoding UTF8 | ConvertFrom-Json).PSObject.Properties.Name
$texts | Where-Object { $known -cnotcontains $_ -and $known -cnotcontains ($_ -replace '\{0\}', '{n}') }
