# Starts Lyra over and over, each time together with a player, as when Windows starts both.
# Every time the words have to be there within a few seconds, in the colour of the cover.
# Says what there was instead when they are not.
#
#   tools/check/starts.ps1 -Bin target/release -Times 20
param([string]$Bin = 'target/release', [int]$Times = 20, [string]$Out = 'shots')
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$lyra = (Resolve-Path "$Bin/Lyra.exe").Path
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.Runtime.WindowsRuntime
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text;
public static class S {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint which);
  [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h, int i);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  struct R { public int L, T, Rt, B; }
  static string Tell(IntPtr h) {
    var c = new StringBuilder(200); GetClassNameW(h, c, 200); R r; GetWindowRect(h, out r); uint p; GetWindowThreadProcessId(h, out p);
    return c + " of " + p + " at " + r.L + "," + r.T + "," + r.Rt + "," + r.B + " style " + GetWindowLongW(h, -16).ToString("x") + " " + GetWindowLongW(h, -20).ToString("x");
  }
  public static string Windows() {
    var s = new StringBuilder("in front: " + Tell(GetForegroundWindow()) + "\n");
    for (var h = GetTopWindow(IntPtr.Zero); h != IntPtr.Zero; h = GetWindow(h, 2)) if (IsWindowVisible(h)) s.Append("  " + Tell(h) + "\n");
    return s.ToString();
  }
  // How much of the middle of a picture has a colour near this hue, and how much has any.
  public static int[] Near(Bitmap b, double hue) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d);
    int near = 0, any = 0;
    for (int y = b.Height / 10; y < b.Height * 9 / 10; y += 3) for (int x = b.Width * 15 / 100; x < b.Width * 85 / 100; x += 3) {
      var c = Color.FromArgb(a[y * b.Width + x]);
      if (Math.Max(c.R, Math.Max(c.G, c.B)) - Math.Min(c.R, Math.Min(c.G, c.B)) <= 60) continue;
      any++; var off = Math.Abs(c.GetHue() - hue); if (Math.Min(off, 360 - off) < 35) near++;
    }
    return new[] { near, any };
  }
}
'@
[S]::SetProcessDPIAware() | Out-Null
function Shot {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $g.Dispose()
  return $i
}
# What Windows says is playing.
function Players {
  $as = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
  $wait = { param($op, $type) $t = $as.MakeGenericMethod($type).Invoke($null, @($op)); if ($t.Wait(3000)) { $t.Result } }
  $kind = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
  $props = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties, Windows.Media.Control, ContentType = WindowsRuntime]
  foreach ($s in (& $wait ($kind::RequestAsync()) $kind).GetSessions()) {
    $p = & $wait ($s.TryGetMediaPropertiesAsync()) $props; $t = $s.GetTimelineProperties()
    "  $($s.SourceAppUserModelId): $($p.Artist) - $($p.Title), $($s.GetPlaybackInfo().PlaybackStatus), $($t.Position) of $($t.EndTime) at $($t.LastUpdatedTime.ToString('HH:mm:ss.fff')), cover $($null -ne $p.Thumbnail)"
  }
}

$home_ = "$env:APPDATA/Lyra"
New-Item -ItemType Directory -Force "$home_/lyrics" | Out-Null
Copy-Item "$here/*.lrc" "$home_/lyrics/"
[IO.File]::WriteAllText("$home_/settings.json", '{"style":"wall"}')
Copy-Item "$Bin/examples/fake_player.exe" "$Bin/Spotify.exe" -Force
$under = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$here/target.ps1`"", '-Out', "`"$Out/clicks.txt`"" -PassThru -WindowStyle Hidden
Start-Sleep 4
$songs = @('Many Voices', 60, 14, 'cover.png', 45), @('Paper Boats', 47, 11, 'cover-red.png', 355)
$missed = 0
for ($n = 0; $n -lt $Times; $n++) {
  $song = $songs[$n % 2]; $late = (0, 0, 0, 200, 600)[$n % 5]
  $env:COVER = "$here/$($song[3])"
  $music = Start-Process "$Bin/Spotify.exe" -ArgumentList "`"$($song[0])`"", 'Lyra', $song[1], $song[2] -PassThru -RedirectStandardOutput "$Out/player.txt" -RedirectStandardError "$Out/player-errors.txt" -WindowStyle Hidden
  Start-Sleep -Milliseconds $late
  $timer = [Diagnostics.Stopwatch]::StartNew()
  $app = Start-Process $lyra -ArgumentList '--tray' -PassThru
  $any = 0; $right = 0
  while (-not $right -and $timer.ElapsedMilliseconds -lt 8000) {
    Start-Sleep -Milliseconds 60
    $i = Shot; $c = [S]::Near($i, $song[4])
    if (-not $any -and $c[1] -gt 1000) { $any = $timer.ElapsedMilliseconds }
    if ($c[0] -gt 1000 -and $c[0] -gt $c[1] * 0.8) { $right = $timer.ElapsedMilliseconds }
    if ($right) { $i.Dispose() }
  }
  if ($right) { "PASS  start $($n + 1), $($song[0]), player $late ms before: words after $any ms, in their colour after $right ms" }
  else {
    $missed++
    "FAIL  start $($n + 1), $($song[0]), player $late ms before: words after $any ms, never in their colour ($($c[0]) of $($c[1]) points)"
    "Lyra $(if ($app.HasExited) { "is gone, $($app.ExitCode)" } else { "runs as $($app.Id)" }), the player $(if ($music.HasExited) { "is gone, $($music.ExitCode)" } else { "runs as $($music.Id)" })"
    [S]::Windows()
    try { Players } catch { "$_" }
    Get-Content "$home_/settings.json" -Raw
    $s = New-Object System.Drawing.Bitmap $i, 960, ([int](960 * $i.Height / $i.Width)); $m = New-Object System.IO.MemoryStream
    $s.Save($m, [System.Drawing.Imaging.ImageFormat]::Jpeg); $t = [Convert]::ToBase64String($m.ToArray())
    for ($k = 0; $k -lt $t.Length; $k += 4000) { "IMG start-$($n + 1) " + $t.Substring($k, [Math]::Min(4000, $t.Length - $k)) }
  }
  Stop-Process -Id $app.Id, $music.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 700
}
Stop-Process -Id $under.Id -Force -ErrorAction SilentlyContinue
"$($Times - $missed) of $Times starts as they should be"
if ($missed) { exit 1 }
