# Splits a foxhound log's fps lines by the A/B phase (the "ask-priority switch <ms> on|off" line before them) and
# prints the averages of each phase: fps, ms/frame, preparing, copies, on the GPU, copying back, draws, dropped.
# Usage: ab-mesure.ps1 [log path]  (default: the newest log). ASCII only, PS 5.1.
param([string]$Log)
if (-not $Log) { $Log = (Get-ChildItem (Join-Path $env:LOCALAPPDATA 'foxhound\logs') -Filter *.log | Sort-Object LastWriteTime | Select-Object -Last 1).FullName }
$fps = [regex]'([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB.*?; ([\d.]+) on the GPU; ([\d.]+) copying back.*?\), (\d+) draws/frame, dropped (\d+) without a host pipeline'
$sw = [regex]'ask-priority switch \d+ (on|off)'
$phase = $null
# the game keeps its log open for writing: read with sharing
$reader = New-Object IO.StreamReader((New-Object IO.FileStream($Log, 'Open', 'Read', 'ReadWrite')))
$lines = while ($null -ne ($l = $reader.ReadLine())) { $l }
$reader.Close()
$rows = foreach ($line in $lines) {
    $m = $sw.Match($line); if ($m.Success) { $phase = $m.Groups[1].Value; continue }
    if (-not $phase) { continue }
    $m = $fps.Match($line); if (-not $m.Success) { continue }
    $g = $m.Groups
    [pscustomobject]@{ phase = $phase; fps = [double]$g[1].Value; ms = [double]$g[2].Value; prep = [double]$g[3].Value
        copies = [double]$g[4].Value; mb = [double]$g[5].Value; gpu = [double]$g[6].Value; back = [double]$g[7].Value
        draws = [int]$g[8].Value; dropped = [int]$g[9].Value }
}
$Log
foreach ($p in 'off', 'on') {
    $r = @($rows | Where-Object phase -eq $p)
    if (-not $r.Count) { "$p : no fps line"; continue }
    $avg = { param($k) [Math]::Round((($r | Measure-Object $k -Average).Average), 1) }
    "{0,-3} n={1,3} fps={2} ms={3} prep={4} copies={5}ms/{6}MB gpu={7} back={8} draws={9} dropped={10}" -f $p, $r.Count,
        (& $avg fps), (& $avg ms), (& $avg prep), (& $avg copies), (& $avg mb), (& $avg gpu), (& $avg back), (& $avg draws), (& $avg dropped)
}
