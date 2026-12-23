param([string]$Missing)
$root = Split-Path $PSScriptRoot
$sources = Get-ChildItem "$root\android\app\src\main\java", "$root\agent\src" -Recurse -Include *.kt, *.js, *.rs, *.html |
    Where-Object { $_.Name -notlike 'tests*' -and $_.Name -ne 'serve.rs' }
$hole = @{
    '.kt' = '\$\{(?>[^{}"]+|"(?:\\.|[^"\\\r\n])*"|\{(?<d>)|\}(?<-d>))*(?(d)(?!))\}|\$[A-Za-z_]\w*'
    '.js' = '\$\{(?>[^{}"''`]+|"(?:\\.|[^"\\\r\n])*"|''(?:\\.|[^''\\\r\n])*''|`(?:\\.|[^`\\])*`|\{(?<d>)|\}(?<-d>))*(?(d)(?!))\}'
    '.rs' = '(?<!\{)\{[A-Za-z_0-9.]*(?::[^{}]*)?\}(?!\})'
}
$literals = @{
    '.kt' = '''(?:\\.|[^''\\\r\n])''|"(?:\\.|' + $hole['.kt'] + '|[^"\\\r\n])*"'
    '.js' = '//[^\r\n]*|"(?:\\.|[^"\\\r\n])*"|''(?:\\.|[^''\\\r\n])*''|`(?:' + $hole['.js'] + '|\\.|[^`\\])*`'
    '.rs' = '''(?:\\.|[^''\\\r\n])''|"(?:\\.|[^"\\\r\n])*"'
}

function Read-Literals($code, $kind) {
    foreach ($literal in [regex]::Matches($code, $literals[$kind])) {
        if ($literal.Value[0] -ne '"' -and $literal.Value[0] -ne '`' -and ($kind -ne '.js' -or $literal.Value[0] -ne '''')) { continue }
        $text = $literal.Value.Substring(1, $literal.Value.Length - 2)
        $found = [regex]::Matches($text, $hole[$kind])
        if ($kind -ne '.rs') { foreach ($inner in $found) { Read-Literals $inner.Value.Substring(1) $kind } }
        for ($index = $found.Count - 1; $index -ge 0; $index--) {
            $text = $text.Remove($found[$index].Index, $found[$index].Length).Insert($found[$index].Index, "{$index}")
        }
        $text.Replace('\"', '"').Replace("\'", "'")
    }
}

$texts = foreach ($file in $sources) {
    $code = [IO.File]::ReadAllText($file.FullName) -replace '(?s)#\[cfg\(test\)\].*$', ''
    $found = if ($file.Extension -eq '.html') {
        [regex]::Matches($code, '>([^<>]+)<|(?:aria-label|title|placeholder)="([^"]+)"') | ForEach-Object { ($_.Groups[1].Value + $_.Groups[2].Value).Trim() }
    } else {
        Read-Literals $code $file.Extension
    }
    $found | Where-Object {
        ($_ -cmatch '^(\{\d\} )?[A-Z][a-z''’]*([ ,.:?]|$)' -or $_ -cmatch '^(\{\d\} [a-z]+|[a-z]+ \{\d\})[A-Za-z0-9 ,.''’{}%]*$') -and
        $_ -cnotmatch '^(GET|POST|PUT|HTTP|Bearer|Content)\b|\\|::|^[A-Z][a-z]+\.[a-z]'
    }
}
$texts = $texts | Sort-Object -Unique -CaseSensitive
if (-not $Missing) { return $texts }
$known = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($key in (Get-Content "$root\android\app\src\main\assets\lang\$Missing.json" -Raw -Encoding UTF8 | ConvertFrom-Json).PSObject.Properties.Name) {
    [void]$known.Add($key.Replace('{n}', '{0}'))
}
$texts | Where-Object { -not $known.Contains($_) }
