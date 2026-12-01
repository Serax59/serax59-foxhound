# Summary of foxhound play logs: gameplay frame-rate lines (over 3000 draws), the texture queue (full readings,
# textures waiting), free space inside texture blocks, the card's memory by holder, host memory pressure.
# Usage: mesure-session.ps1 [log names...]  (default: the newest log). Reads logs the game still writes. ASCII only.
$dir = Join-Path $env:LOCALAPPDATA 'foxhound\logs'
$names = if ($args.Count) { $args } else { @((Get-ChildItem $dir -Filter *.log | Sort-Object LastWriteTime | Select-Object -Last 1).Name) }
$fpsRe = [regex]'([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing.*?; ([\d.]+) on the GPU; ([\d.]+) copying back.*?\), (\d+) draws/frame'
foreach ($name in $names) {
    $path = Join-Path $dir $name
    $r = New-Object IO.StreamReader((New-Object IO.FileStream($path, 'Open', 'Read', 'ReadWrite')))
    $t = $r.ReadToEnd(); $r.Close()
    $m = @($fpsRe.Matches($t) | Where-Object { [int]$_.Groups[6].Value -gt 3000 })
    $avg = { param($i) if ($m.Count) { [Math]::Round((($m | ForEach-Object { [double]$_.Groups[$i].Value }) | Measure-Object -Average).Average, 1) } else { 0 } }
    $room = @([regex]::Matches($t, "texture queue's room: .*?(no room|room)"))
    $full = @($room | Where-Object { $_.Groups[1].Value -eq 'no room' }).Count
    $wait = @([regex]::Matches($t, '(\d+) waiting, \d+ passed over unmapped') | ForEach-Object { [int]$_.Groups[1].Value })
    $blocks = @([regex]::Matches($t, 'texture blocks: .*? (\d+) MB held by textures, (\d+) MB free in them'))
    $free = if ($blocks.Count) { [int](($blocks | ForEach-Object { [int]$_.Groups[2].Value }) | Measure-Object -Average).Average } else { -1 }
    $mem = [regex]::Matches($t, "the card's memory by what holds it: ([^;]+); host textures (\d+) MB") | Select-Object -Last 1
    $press = [regex]::Matches($t, 'host memory pressure: limiting').Count
    $name
    "  gameplay lines n=$($m.Count) fps=$(& $avg 1) prep=$(& $avg 3) gpu=$(& $avg 4) back=$(& $avg 5) draws=$(& $avg 6)"
    "  texture queue full: $full of $($room.Count) readings; textures waiting avg " + [int](($wait | Measure-Object -Average).Average)
    "  free inside texture blocks avg $free MB; host memory pressure entered $press times"
    if ($mem) { '  ' + $mem.Groups[1].Value + ', host textures ' + $mem.Groups[2].Value + ' MB' }
}
