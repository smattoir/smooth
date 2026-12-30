# See .github/workflows/panels.yml. Two windows with something shining through: whatever comes to the front, the glass has to be
# right below it, or the other one can be read through it. And one in full screen without a frame, like a film, lets nothing through. `-Exe`: the program to look at.
param([string]$Exe = 'target/debug/smooth.exe')
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class O {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
  [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern int SetWindowLongW(IntPtr h, int i, int v);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint f);
  public static string Name(IntPtr h) { var c = new StringBuilder(200); GetClassNameW(h, c, 200); if (c.ToString() == "SmoothUnder") return "glass"; var b = new StringBuilder(200); GetWindowTextW(h, b, 200); return b.ToString(); }
  public static int Alpha(IntPtr h) { uint k, f; byte a; return GetLayeredWindowAttributes(h, out k, out a, out f) ? a : 255; }
  public static List<IntPtr> All() { var v = new List<IntPtr>(); EnumWindows((h, l) => { if (IsWindowVisible(h)) v.Add(h); return true; }, IntPtr.Zero); return v; }
}
'@
$env:SMOOTH_HOME = Join-Path $env:RUNNER_TEMP "order-$(Get-Random)"
New-Item -ItemType Directory -Force $env:SMOOTH_HOME | Out-Null
"[general]`nwelcomed = true`nupdates = false`n[extras]`noutline = `"glass`"`nsheer = 14`nglass_all = true`n" | Set-Content "$env:SMOOTH_HOME\config.toml" -Encoding utf8NoBOM
$forms = 'One', 'Two' | ForEach-Object {
  Start-Process powershell -PassThru -ArgumentList "-NoProfile -WindowStyle Hidden -Command `"Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form; `$f.Text = '$_'; `$f.StartPosition = 'Manual'; `$f.Left = 40; `$f.Top = 40; `$f.Width = 600; `$f.Height = 400; [Windows.Forms.Application]::Run(`$f)`""
}
Start-Sleep 8
Start-Process (Resolve-Path $Exe).Path -WindowStyle Hidden
Start-Sleep 12
function Order { ([O]::All() | ForEach-Object { [O]::Name($_) } | Where-Object { $_ -in 'One', 'Two', 'glass' }) -join ' ' }
$one = [O]::All() | Where-Object { [O]::Name($_) -eq 'One' } | Select-Object -First 1
$two = [O]::All() | Where-Object { [O]::Name($_) -eq 'Two' } | Select-Object -First 1
"Alpha: $([O]::Alpha($one)) and $([O]::Alpha($two))"
$bad = 0
if ([O]::Alpha($one) -eq 255) { $bad++; 'BAD  nothing shines through at all' }
foreach ($n in 1..4) {
  # The one in front goes right behind the other, and so between that and its glass. No window is activated by it.
  $first = [O]::All() | Where-Object { $_ -in $one, $two } | Select-Object -First 1
  $h = if ($first -eq $one) { $two } else { $one }
  $before = Order
  [void][O]::SetWindowPos($first, $h, 0, 0, 0, 0, 0x13)
  Start-Sleep -Milliseconds 300; $soon = Order
  Start-Sleep -Milliseconds 1500; $late = Order
  $ok = $late -match '^(One|Two) glass (One|Two) glass' -and $late.Substring(0, 3) -ne $before.Substring(0, 3)
  "{0}  {1} to the front: before [$before], after 0.3 s [{2}], after 1.8 s [{3}]" -f $(if ($ok) { 'ok ' } else { 'BAD' }), [O]::Name($h), $soon, $late
  if (!$ok) { $bad++ }
}
# What a browser does with a film: the frame goes, then the window covers the screen; later both come back.
$style = [O]::GetWindowLongW($two, -16)
foreach ($n in 1..2) {
  [void][O]::SetWindowLongW($two, -16, $style -band -bnot 0x00CF0000)
  [void][O]::SetWindowPos($two, [IntPtr]::Zero, 0, 0, [O]::GetSystemMetrics(0), [O]::GetSystemMetrics(1), 0x30)
  Start-Sleep -Milliseconds 1500; $film = [O]::Alpha($two)
  [void][O]::SetWindowLongW($two, -16, $style)
  [void][O]::SetWindowPos($two, [IntPtr]::Zero, 40, 40, 600, 400, 0x30)
  Start-Sleep -Milliseconds 2500; $after = [O]::Alpha($two); $late = Order
  $ok = $film -eq 255 -and $after -lt 255 -and $late -match 'Two glass'
  "{0}  a film in full screen: alpha $film, afterwards $after [$late]" -f $(if ($ok) { 'ok ' } else { 'BAD' })
  if (!$ok) { $bad++ }
}
& (Resolve-Path $Exe).Path --quit
$forms | Where-Object { !$_.HasExited } | ForEach-Object { $_.Kill() }
Start-Sleep 3
if ($bad) { throw "$bad of them are wrong" }
