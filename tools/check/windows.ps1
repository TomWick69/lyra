# Runs the real Lyra.exe on Windows beside a stand-in player that uses the real
# Windows media controls, presses real keys, clicks through the overlay, and takes
# pictures of it all.
#
#   tools/check/windows.ps1 -Bin target/release -Out shots
#
# -Inline also writes small copies of the pictures into the log.
param([string]$Bin = 'target/release', [string]$Out = 'shots', [switch]$Inline)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$lyra = (Resolve-Path "$Bin/Lyra.exe").Path
$failed = @()

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W {
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint which);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  public struct R { public int L, T, Rt, B; }
}
'@
[W]::SetProcessDPIAware() | Out-Null
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { "resolution stays: $_" }

function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $i.Save("$Out/$name.png"); $g.Dispose()
  return $i
}
# Takes pictures until something can be seen on one, for twenty seconds at most: where no
# graphics card draws, it takes its time to get to the screen. $took says how long it was.
function See($name, [scriptblock]$what) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do { $i = Shot $name; $seen = & $what $i } while (-not $seen -and $clock.ElapsedMilliseconds -lt 20000)
  $script:took = $clock.ElapsedMilliseconds
  return $i
}
function Keys([byte[]]$k) {
  foreach ($x in $k) { [W]::keybd_event($x, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 30 }
  [array]::Reverse($k)
  foreach ($x in $k) { [W]::keybd_event($x, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 30 }
}
function Click($x, $y) {
  [W]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 150
  [W]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 40; [W]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
}
function Check($what, $ok) {
  if ($ok) { "PASS  $what" } else { "FAIL  $what"; $script:failed += $what }
}
$file = "$env:APPDATA/Lyra/settings.json"
function Settings { Get-Content $file -Raw | ConvertFrom-Json }
# Changes settings while Lyra is closed.
function Change([scriptblock]$how) {
  $s = Settings; & $how $s
  [IO.File]::WriteAllText($file, ($s | ConvertTo-Json -Depth 20))
}
function Overlay { [W]::FindWindowW('LyraOverlay', [NullString]::Value) }
# Only the stage takes clicks itself.
function Passes { return ([W]::GetWindowLongW((Overlay), -20) -band 0x20) -eq 0x20 }
function Taskbar { [W]::FindWindowW('Shell_TrayWnd', [NullString]::Value) }
# Whether one window is in front of another.
function InFront($a, $b) {
  for ($h = [W]::GetWindow($a, 2); $h -ne [IntPtr]::Zero; $h = [W]::GetWindow($h, 2)) { if ($h -eq $b) { return $true } }
  return $false
}
# The bright window beneath is what shows here, unless something covers it.
function Covered($i) { $p = $i.GetPixel([int]($i.Width*0.25), [int]($i.Height*0.8)); return $p.R -lt 170 -or $p.G -lt 170 }
# How many of a grid of pixels are strongly coloured, as lyrics and light are and
# a grey window is not.
function Coloured($i, $x0, $y0, $x1, $y1, $step = 3) {
  $n = 0
  for ($y = $y0; $y -lt $y1; $y += $step) { for ($x = $x0; $x -lt $x1; $x += $step) {
    $p = $i.GetPixel($x, $y); $hi = [Math]::Max($p.R, [Math]::Max($p.G, $p.B)); $lo = [Math]::Min($p.R, [Math]::Min($p.G, $p.B))
    if ($hi - $lo -gt 60) { $n++ } } }
  return $n
}

# Whether there are words in the middle just now. Between two phrases there are none.
function Words($i) { return (Coloured $i ($i.Width*0.2) ($i.Height*0.3) ($i.Width*0.8) ($i.Height*0.7) 6) -gt 100 }

# The hue most of the strongly coloured pixels in some boxes have, in degrees, or -1 without any.
function Hue($i, $boxes) {
  $bins = New-Object int[] 24
  foreach ($b in $boxes) { for ($y = [int]$b[1]; $y -lt $b[3]; $y += 3) { for ($x = [int]$b[0]; $x -lt $b[2]; $x += 3) {
    $p = $i.GetPixel($x, $y)
    if ([Math]::Max($p.R, [Math]::Max($p.G, $p.B)) - [Math]::Min($p.R, [Math]::Min($p.G, $p.B)) -gt 60) { $bins[[int][Math]::Floor($p.GetHue() / 15) % 24]++ } } } }
  $most = ($bins | Measure-Object -Maximum).Maximum
  if ($most -eq 0) { return -1 }
  return [array]::IndexOf($bins, [int]$most) * 15 + 7
}
function Apart($a, $b) { $d = [Math]::Abs($a - $b); return [Math]::Min($d, 360 - $d) }
# Words, light and cover have to agree.
function Agree($what, $i, $cover) {
  $w = $i.Width; $h = $i.Height
  $words = Hue $i @(, @(($w*0.2), ($h*0.3), ($w*0.8), ($h*0.7)))
  $light = Hue $i @(@(0, 0, $w, 8), @(0, 0, 8, $h), @(($w-8), 0, $w, $h))
  "hue of the cover $cover, the words $words, the light $light"
  Check $what ($words -ge 0 -and $light -ge 0 -and (Apart $words $cover) -le 30 -and (Apart $light $cover) -le 30)
}

# A song, its cover, and lyrics of its own, so nothing is fetched.
New-Item -ItemType Directory -Force "$env:APPDATA/Lyra/lyrics" | Out-Null
Copy-Item "$here/*.lrc" "$env:APPDATA/Lyra/lyrics/"
Copy-Item "$Bin/examples/fake_player.exe" "$Bin/Spotify.exe" -Force
$env:COVER = "$here/cover.png"
function Play($title, $length, $from) {
  Start-Process "$Bin/Spotify.exe" -ArgumentList "`"$title`"", 'Lyra', $length, $from -PassThru -RedirectStandardOutput "$Out/player.txt" -RedirectStandardError "$Out/player-errors.txt" -WindowStyle Hidden
}
$music = Play 'Paper Boats' 47 0
$clicks = "$Out/clicks.txt"
$under = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$here/target.ps1`"", '-Out', "`"$clicks`"" -PassThru -WindowStyle Hidden
Start-Sleep 4
$timer = [Diagnostics.Stopwatch]::StartNew()
$app = Start-Process $lyra -ArgumentList '--tray' -PassThru
while ($timer.ElapsedMilliseconds -lt 5000 -and -not [W]::IsWindowVisible((Overlay))) { Start-Sleep -Milliseconds 20 }
$took = $timer.ElapsedMilliseconds
"from start to lyrics: $took ms"
Check 'they are there at once' ($took -lt 2500)
Start-Sleep 5
Check 'Lyra stays running' (-not $app.HasExited)

$i = See '1-overlay' { Words $args[0] }; Start-Sleep -Milliseconds 700
$j = Shot '2-overlay'
$w = $i.Width; $h = $i.Height
"screen: $w x $h"
$words = (Coloured $i ($w*0.2) ($h*0.35) ($w*0.8) ($h*0.65)) + (Coloured $j ($w*0.2) ($h*0.35) ($w*0.8) ($h*0.65))
$light = (Coloured $i 0 0 $w 8) + (Coloured $i 0 0 8 $h) + (Coloured $i ($w-8) 0 $w $h)
"coloured points: words $words, edge $light"
Check 'words are drawn over the window' ($words -gt 60)
Check 'light is drawn at the edge' ($light -gt 60)
Check 'the window underneath shows through' (-not (Covered $i))
Agree 'words and light have the colour of the cover' $i 45

$o = Overlay
Check 'there is an overlay' ($o -ne [IntPtr]::Zero)
Check 'it lets clicks through and is never focused' (([W]::GetWindowLongW($o, -20) -band 0x08000020) -eq 0x08000020)
Click ([int]($w*0.5)) ([int]($h*0.5)); Start-Sleep 1
Check 'a click lands on the window underneath' (Test-Path $clicks)
$bar = Taskbar; $r = New-Object W+R; [W]::GetWindowRect($bar, [ref]$r) | Out-Null
"taskbar: $($r.L),$($r.T) to $($r.Rt),$($r.B)"
Check 'it is behind the taskbar' (InFront $bar $o)
Check 'and in front of the window underneath' (InFront $o ([W]::FindWindowW([NullString]::Value, 'Something underneath')))
# The light takes some seconds to come round to the bottom.
$bars = 1..8 | ForEach-Object { Start-Sleep -Milliseconds 400; Coloured (Shot '2-taskbar') 0 ($r.T+2) $w ($r.B-1) }

$cpu = (Get-Process -Id $app.Id).CPU; Start-Sleep 6
$used = ((Get-Process -Id $app.Id).CPU - $cpu) / 6 * 100
"processor while playing, drawing in software: {0:N0}% of one core; memory {1:N0} MB" -f $used, ((Get-Process -Id $app.Id).WorkingSet64 / 1MB)

$ctrl = 0x11; $alt = 0x12
Keys @($ctrl, $alt, 0x4C); Start-Sleep 2      # Ctrl Alt L
Check 'the shortcut turns Lyra off' ((Settings).on -eq $false)
$i = Shot '3-off'
Check 'nothing is left on screen' ((Coloured $i ($w*0.2) ($h*0.35) ($w*0.8) ($h*0.65)) -lt 5 -and -not [W]::IsWindowVisible((Overlay)))
$plain = Coloured $i 0 ($r.T+2) $w ($r.B-1)
"coloured points on the taskbar: $($bars -join ', ') with the light on, $plain without"
Check 'the light leaves the taskbar alone' (($bars | ForEach-Object { [Math]::Abs($_ - $plain) } | Measure-Object -Maximum).Maximum -lt 60)
$cpu = (Get-Process -Id $app.Id).CPU; Start-Sleep 4
"processor while off: {0:N1}% of one core" -f (((Get-Process -Id $app.Id).CPU - $cpu) / 4 * 100)
Keys @($ctrl, $alt, 0x4C); Start-Sleep 2
Check 'and on again' ((Settings).on -eq $true)
Keys @($ctrl, $alt, 0xBE); Start-Sleep 2      # Ctrl Alt .
Check 'the shortcut changes the style' ((Settings).style -eq 'ship')
Shot '4-next-style' | Out-Null
Keys @($ctrl, $alt, 0xBC); Start-Sleep 1

Keys @($ctrl, $alt, 0x4B); Start-Sleep 3      # Ctrl Alt K
$i = See '5-stage' { Covered $args[0] }
Check 'the stage covers the screen' (Covered $i)
Check 'and the taskbar' (InFront (Overlay) $bar)
Check 'the stage takes the keyboard' ([W]::GetForegroundWindow() -eq (Overlay))
Keys @(0x20); Start-Sleep 2                   # Space
Check 'space on the stage reaches the player' ((Get-Content "$Out/player.txt" -Raw) -match 'button 1')
Keys @(0x20); Start-Sleep 1
Keys @(0x1B); $timer.Restart()                # Esc
while (-not (Passes) -and $timer.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 20 }
$shut = $timer.ElapsedMilliseconds
$i = See '6-after-stage' { -not (Covered $args[0]) }
"from Esc to the end of the stage: $shut ms, and off the screen $took ms later"
Check 'Esc closes the stage' (-not (Covered $i))
Check 'and the light goes back behind the taskbar' (InFront $bar (Overlay))
Keys @($ctrl, $alt, 0x4B); Start-Sleep 3
$open = -not (Passes)
Keys @($alt, 0x09); $timer.Restart()          # Alt Tab, which can take Windows a while
while (-not (Passes) -and $timer.ElapsedMilliseconds -lt 20000) { Start-Sleep -Milliseconds 50 }
Start-Sleep 1
Shot '6-gone-elsewhere' | Out-Null
Check 'going to another window closes the stage' ($open -and (Passes) -and [W]::GetForegroundWindow() -ne (Overlay))

# A second Lyra asks the first to show its window.
Remove-Item $clicks -ErrorAction SilentlyContinue
$second = Start-Process $lyra -PassThru
Start-Sleep 3
Check 'a second Lyra steps aside' $second.HasExited
$main = [W]::FindWindowW('LyraWindow', [NullString]::Value)
Check 'and the first one shows its window' ([W]::IsWindowVisible($main))
Check 'the lyrics go under it' (([W]::GetWindowLongW((Overlay), -20) -band 8) -eq 0 -and [W]::IsWindowVisible((Overlay)))
Shot '7-window' | Out-Null
Click ([int]($w*0.9)) ([int]($h*0.85)); Start-Sleep 1
Check 'and back on top when another window is used' (([W]::GetWindowLongW((Overlay), -20) -band 8) -eq 8)
Stop-Process -Id $app.Id -Force; Start-Sleep 1

foreach ($p in 'styles', 'look', 'light', 'stage', 'settings') {
  $a = Start-Process $lyra -ArgumentList '--page', $p -PassThru
  Start-Sleep 5
  Shot "8-$p" | Out-Null
  Check "page $p opens" (-not $a.HasExited)
  Stop-Process -Id $a.Id -Force; Start-Sleep 1
}

# The other choices for the taskbar, a stage as it was set in the first version, and the screen
# saver. In one style, as others would paint the place that is looked at.
Change { param($s) $s.light.taskbar = 'Over'; $s.stage.backdrop = 'Black'; $s.within.on = $false }
$a = Start-Process $lyra -ArgumentList '--tray' -PassThru
Start-Sleep 5
$most = (1..8 | ForEach-Object { Start-Sleep -Milliseconds 400; Coloured (Shot '9-over-taskbar') 0 ($r.T+2) $w ($r.B-1) } | Measure-Object -Maximum).Maximum
Check 'the light can go over the taskbar' ((InFront (Overlay) $bar) -and $most -gt $plain + 200)
Keys @($ctrl, $alt, 0x4B); Start-Sleep 3
function Black($i) { $c = $i.GetPixel([int]($w*0.25), [int]($h*0.8)); return $c.R -lt 12 -and $c.G -lt 12 -and $c.B -lt 12 }
Check 'the stage can be black' (Black (See '9-black-stage' { Black $args[0] }))
Stop-Process -Id $a.Id -Force; Start-Sleep 1
Change { param($s) $s.light.taskbar = 'Behind'; $s.stage.backdrop = 'Picture'; $s.stage.picture = "$here\cover.png"; $s.stage.blur = 0; $s.stage.opacity = 1; $s.stage.darkness = 0; $s.stage.face = 'Flip' }

$a = Start-Process $lyra -ArgumentList '/s' -PassThru
Start-Sleep 4
function Corner($i) { return Coloured $i ($w*0.6) ($h*0.6) ($w*0.95) ($h*0.95) }
$i = See '9-screen-saver' { (Corner $args[0]) -gt 2000 }
Check 'the screen saver runs' (-not $a.HasExited -and (Covered $i))
"coloured points of the picture: $(Corner $i), $took ms later"
Check 'with a picture of its own' ((Corner $i) -gt 2000)
$timer.Restart()
[W]::SetCursorPos(300, 300) | Out-Null; [W]::mouse_event(1, 60, 60, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 200; [W]::mouse_event(1, 60, 60, 0, [IntPtr]::Zero)
while (-not $a.HasExited -and $timer.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 20 }
"from a move of the mouse to the end of it: $($timer.ElapsedMilliseconds) ms"
Check 'moving the mouse ends it' $a.HasExited
Get-ChildItem $Out/*.txt | ForEach-Object { "--- $($_.Name)"; Get-Content $_ }

# One song after another: the style moves on, and the colours are those of the new cover,
# though the player hands out the old one for a second, and the old position for a while.
Stop-Process -Id $music.Id -Force; Start-Sleep 1
Copy-Item "$here/Lyra - Paper Boats.lrc" "$env:APPDATA/Lyra/lyrics/Lyra - Red Boats.lrc"
Change { param($s) $s.within.on = $true; $s.style = 'visual'; $s.chain.change = 'InOrder'; $s.chain.styles = @('visual', 'karaoke') }
$env:NEXT = 'Red Boats'; $env:NEXT_COVER = "$here/cover-red.png"
$music = Play 'Paper Boats' 20 11
$env:NEXT = ''
$a = Start-Process $lyra -ArgumentList '--tray' -PassThru
Start-Sleep 5
Agree 'the first song has its colours' (See '9-first-song' { Words $args[0] }) 45
Check 'and the style that was on' ((Settings).style -eq 'visual')
Start-Sleep 13
Agree 'the next song has its own colours' (See '9-next-song' { Words $args[0] }) 355
"the style is $((Settings).style)"
Check 'and the next style in the list' ((Settings).style -eq 'karaoke')
Stop-Process -Id $a.Id -Force; Start-Sleep 1

# Another style with every part of a song, and the same again when its chorus comes back. One
# of the two keeps to the middle, and the other goes all over the screen.
Stop-Process -Id $music.Id -Force; Start-Sleep 1
Change { param($s) $s.style = 'butter'; $s.chain.change = 'Never'; $s.chain.styles = @('butter', 'wall'); $s.within.pick = 'Listed'; $s.light.on = $false }
# The first line of the wall is about a quarter down the screen, and the camera moves it, so
# what counts reaches a little further. The words in the middle never come that far.
function Outside($i) { (Coloured $i ($w*0.15) ($h*0.08) ($w*0.85) ($h*0.3)) + (Coloured $i ($w*0.15) ($h*0.7) ($w*0.85) ($h*0.92)) }
$music = Play 'Two Rivers' 48 3
$timer.Restart()
$a = Start-Process $lyra -ArgumentList '--tray' -PassThru
function Until($ms) { Start-Sleep -Milliseconds ([Math]::Max($ms - $timer.ElapsedMilliseconds, 1)) }
Until 5500; $verse = Outside (Shot '9-verse')
# The cut itself, for someone to see.
Until 7600; 1..12 | ForEach-Object { Shot "9-cut-$_" | Out-Null }
Until 13000; $chorus = Outside (Shot '9-chorus')
Until 23500; $next = Outside (Shot '9-next-verse')
Until 34500; $again = Outside (Shot '9-chorus-again')
"coloured points outside the middle: verse $verse, chorus $chorus, next verse $next, chorus again $again"
Check 'the chorus has another style' ($verse -lt 100 -and $chorus -gt 1000)
Check 'the next verse has not that one' ($next -lt 100)
Check 'but the chorus has it again' ($again -gt 1000)
Check 'while the style that is set stays' ((Settings).style -eq 'butter')
Stop-Process -Id $a.Id -Force; Start-Sleep 1

# For a moment the style goes with the words: at 33 seconds somebody walks into spiderwebs, and
# has walked out of them by 39. A web is drawn all over the screen, and the words in the middle
# are not.
Stop-Process -Id $music.Id -Force; Start-Sleep 1
Change { param($s) $s.within.verses = $false; $s.within.singers = $false; $s.within.pick = 'Fit' }
function Around($i) {
  $n = 0
  foreach ($top in 0.08, 0.7) { for ($y = [int]($h*$top); $y -lt $h*($top+0.22); $y += 6) { for ($x = [int]($w*0.15); $x -lt $w*0.85; $x += 6) {
    if ($i.GetPixel($x, $y).G -lt 232) { $n++ } } } }
  return $n
}
$music = Play 'Little Thread' 90 24
$timer.Restart()
$a = Start-Process $lyra -ArgumentList '--tray' -PassThru
Until 6000; $before = Around (Shot '9-words-before')
Until 11500; $web = Around (Shot '9-words-web')
Until 18000; $after = Around (Shot '9-words-after')
"darker points around the middle: before the spider $before, with it $web, after it $after"
Check 'a spider brings its web' ($web -gt 1000)
Check 'and takes it away again' ($before -lt 100 -and $after -lt 100)
Stop-Process -Id $a.Id -Force; Start-Sleep 1
Change { param($s) $s.within.on = $false; $s.light.on = $true }

# A line in each of many scripts, in the typefaces that come with Windows. Whether they
# are written right is for someone to see.
foreach ($k in @('wall', 14), @('wall', 38), @('codestyle', 24)) {
  Stop-Process -Id $music.Id -Force; Start-Sleep 1
  Change { param($s) $s.style = $k[0] }
  $music = Play 'Many Voices' 60 $k[1]
  $timer.Restart()
  $a = Start-Process $lyra -ArgumentList '--tray' -PassThru
  $seen = 0
  while (-not $seen -and $timer.ElapsedMilliseconds -lt 20000) {
    Start-Sleep -Milliseconds 100
    $i = Shot "9-voices-$($k[0])-$($k[1])"
    if ((Coloured $i ($w*0.15) ($h*0.1) ($w*0.85) ($h*0.9) 12) -gt 60) { $seen = $timer.ElapsedMilliseconds }
    $i.Dispose()
  }
  "from start to many scripts: $seen ms"
  if ($timer.ElapsedMilliseconds -lt 6000) { Start-Sleep -Milliseconds (6000 - $timer.ElapsedMilliseconds) }
  $i = Shot "9-voices-$($k[0])-$($k[1])"
  Check "many scripts, $($k[0]) at $($k[1]) s" ($seen -and $seen -lt 6000 -and (Coloured $i ($w*0.15) ($h*0.1) ($w*0.85) ($h*0.9)) -gt 1000)
  Stop-Process -Id $a.Id -Force
}

# A newer Lyra takes the place of an older one: of this one with another version written on it,
# which leaves when it is asked to, and of the first that anybody downloaded, which cannot be.
Stop-Process -Id $music.Id -Force; Start-Sleep 1
$bytes = [IO.File]::ReadAllBytes($lyra)
$text = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
$mark = -join [char[]](0xBD, 0x04, 0xEF, 0xFE, 0, 0, 1, 0)
$at = $text.IndexOf($mark, [StringComparison]::Ordinal)
for ($k = 8; $k -lt 16; $k++) { $bytes[$at + $k] = 0 }
$olds = @("$Out/Lyra v0.0.0.exe")
[IO.File]::WriteAllBytes($olds[0], $bytes)
try {
  Invoke-WebRequest 'https://github.com/TomWick69/lyra/releases/download/v0.3.2/Lyra.exe' -OutFile "$Out/Lyra v0.3.2.exe" -UseBasicParsing
  $olds += "$Out/Lyra v0.3.2.exe"
} catch { "no older release to try: $_" }
foreach ($old in $olds) {
  $name = [IO.Path]::GetFileNameWithoutExtension($old)
  $first = Start-Process $old -ArgumentList '--tray' -PassThru
  $null = $first.Handle
  Start-Sleep 4
  $ran = -not $first.HasExited
  $timer.Restart()
  $a = Start-Process $lyra -ArgumentList '--tray' -PassThru
  $went = $first.WaitForExit(9000)
  "$name is gone after $($timer.ElapsedMilliseconds) ms, and says $($first.ExitCode)"
  Start-Sleep 3
  Check "$name makes way for this one" ($ran -and $went -and -not $a.HasExited -and [W]::FindWindowW('LyraWindow', [NullString]::Value) -ne [IntPtr]::Zero)
  if ($old -eq $olds[0]) { Check 'and leaves by itself' ($first.ExitCode -eq 0 -and $timer.ElapsedMilliseconds -lt 7000) }
  $back = Start-Process $old -ArgumentList '--tray' -PassThru
  Start-Sleep 3
  Check 'but does not come back instead of it' ($back.HasExited -and -not $a.HasExited)
  Stop-Process -Id $a.Id -Force; Start-Sleep 1
}
Remove-Item $olds

Stop-Process -Id $under.Id -Force -ErrorAction SilentlyContinue
if ($Inline -or $failed) {
  foreach ($f in Get-ChildItem $Out/*.png) {
    $i = [System.Drawing.Image]::FromFile($f.FullName)
    $s = New-Object System.Drawing.Bitmap 960, ([int](960 * $i.Height / $i.Width))
    $g = [System.Drawing.Graphics]::FromImage($s); $g.InterpolationMode = 'HighQualityBicubic'
    $g.DrawImage($i, 0, 0, $s.Width, $s.Height)
    $m = New-Object System.IO.MemoryStream
    $s.Save($m, [System.Drawing.Imaging.ImageFormat]::Jpeg)
    $t = [Convert]::ToBase64String($m.ToArray())
    "::group::$($f.BaseName)"
    for ($k = 0; $k -lt $t.Length; $k += 4000) { "IMG $($f.BaseName) " + $t.Substring($k, [Math]::Min(4000, $t.Length - $k)) }
    "::endgroup::"
  }
}
if ($failed) { "`n$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
"`nall passed"
