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
function Settings { Get-Content "$env:APPDATA/Lyra/settings.json" -Raw | ConvertFrom-Json }
function Overlay { [W]::FindWindowW('LyraOverlay', [NullString]::Value) }
# How many of a grid of pixels are strongly coloured, as lyrics and light are and
# a grey window is not.
function Coloured($i, $x0, $y0, $x1, $y1) {
  $n = 0
  for ($y = $y0; $y -lt $y1; $y += 3) { for ($x = $x0; $x -lt $x1; $x += 3) {
    $p = $i.GetPixel($x, $y); $hi = [Math]::Max($p.R, [Math]::Max($p.G, $p.B)); $lo = [Math]::Min($p.R, [Math]::Min($p.G, $p.B))
    if ($hi - $lo -gt 60) { $n++ } } }
  return $n
}

# A song, its cover, and lyrics of its own, so nothing is fetched.
New-Item -ItemType Directory -Force "$env:APPDATA/Lyra/lyrics" | Out-Null
Copy-Item "$here/Lyra - Paper Boats.lrc" "$env:APPDATA/Lyra/lyrics/"
Copy-Item "$Bin/examples/fake_player.exe" "$Bin/Spotify.exe" -Force
$env:COVER = "$here/cover.png"
$music = Start-Process "$Bin/Spotify.exe" -ArgumentList '"Paper Boats"', 'Lyra', '47', '0' -PassThru -RedirectStandardOutput "$Out/player.txt" -RedirectStandardError "$Out/player-errors.txt" -WindowStyle Hidden
$clicks = "$Out/clicks.txt"
$under = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$here/target.ps1`"", '-Out', "`"$clicks`"" -PassThru -WindowStyle Hidden
Start-Sleep 4
$app = Start-Process $lyra -ArgumentList '--tray' -PassThru
Start-Sleep 5
Check 'Lyra stays running' (-not $app.HasExited)

$i = Shot '1-overlay'; Start-Sleep -Milliseconds 700
$j = Shot '2-overlay'
$w = $i.Width; $h = $i.Height
"screen: $w x $h"
$words = (Coloured $i ($w*0.2) ($h*0.35) ($w*0.8) ($h*0.65)) + (Coloured $j ($w*0.2) ($h*0.35) ($w*0.8) ($h*0.65))
$light = (Coloured $i 0 0 $w 8) + (Coloured $i 0 ($h-8) $w $h) + (Coloured $i 0 0 8 $h) + (Coloured $i ($w-8) 0 $w $h)
"coloured points: words $words, edge $light"
Check 'words are drawn over the window' ($words -gt 60)
Check 'light is drawn at the edge' ($light -gt 60)
$corner = $i.GetPixel([int]($w*0.25), [int]($h*0.8))
Check 'the window underneath shows through' ($corner.R -gt 200 -and $corner.G -gt 200)

$o = Overlay
Check 'there is an overlay' ($o -ne [IntPtr]::Zero)
Check 'it lets clicks through and is never focused' (([W]::GetWindowLongW($o, -20) -band 0x08000020) -eq 0x08000020)
Click ([int]($w*0.5)) ([int]($h*0.5)); Start-Sleep 1
Check 'a click lands on the window underneath' (Test-Path $clicks)

$cpu = (Get-Process -Id $app.Id).CPU; Start-Sleep 6
$used = ((Get-Process -Id $app.Id).CPU - $cpu) / 6 * 100
"processor while playing, drawing in software: {0:N0}% of one core; memory {1:N0} MB" -f $used, ((Get-Process -Id $app.Id).WorkingSet64 / 1MB)

$ctrl = 0x11; $alt = 0x12
Keys @($ctrl, $alt, 0x4C); Start-Sleep 2      # Ctrl Alt L
Check 'the shortcut turns Lyra off' ((Settings).on -eq $false)
$i = Shot '3-off'
Check 'nothing is left on screen' ((Coloured $i ($w*0.2) ($h*0.35) ($w*0.8) ($h*0.65)) -lt 5 -and -not [W]::IsWindowVisible((Overlay)))
$cpu = (Get-Process -Id $app.Id).CPU; Start-Sleep 4
"processor while off: {0:N1}% of one core" -f (((Get-Process -Id $app.Id).CPU - $cpu) / 4 * 100)
Keys @($ctrl, $alt, 0x4C); Start-Sleep 2
Check 'and on again' ((Settings).on -eq $true)
Keys @($ctrl, $alt, 0xBE); Start-Sleep 2      # Ctrl Alt .
Check 'the shortcut changes the style' ((Settings).style -eq 'ship')
Shot '4-next-style' | Out-Null
Keys @($ctrl, $alt, 0xBC); Start-Sleep 1

Keys @($ctrl, $alt, 0x4B); Start-Sleep 3      # Ctrl Alt K
$i = Shot '5-stage'
$c = $i.GetPixel([int]($w*0.25), [int]($h*0.8))
Check 'the stage covers the screen' ($c.R -lt 60)
Check 'the stage takes the keyboard' ([W]::GetForegroundWindow() -eq (Overlay))
Keys @(0x20); Start-Sleep 2                   # Space
Check 'space on the stage reaches the player' ((Get-Content "$Out/player.txt" -Raw) -match 'button 1')
Keys @(0x20); Start-Sleep 1
Keys @(0x1B); Start-Sleep 2                   # Esc
$i = Shot '6-after-stage'
$c = $i.GetPixel([int]($w*0.25), [int]($h*0.8))
Check 'Esc closes the stage' ($c.R -gt 200)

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

$a = Start-Process $lyra -ArgumentList '/s' -PassThru
Start-Sleep 4
$i = Shot '9-screen-saver'
Check 'the screen saver runs' (-not $a.HasExited -and $i.GetPixel([int]($w*0.25), [int]($h*0.8)).R -lt 60)
[W]::SetCursorPos(300, 300) | Out-Null; [W]::mouse_event(1, 60, 60, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 200; [W]::mouse_event(1, 60, 60, 0, [IntPtr]::Zero)
Start-Sleep 3
Check 'moving the mouse ends it' $a.HasExited

Stop-Process -Id $music.Id, $under.Id -Force -ErrorAction SilentlyContinue
Get-ChildItem $Out/*.txt | ForEach-Object { "--- $($_.Name)"; Get-Content $_ }
if ($Inline) {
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
