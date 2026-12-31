# See .github/workflows/panels.yml. Moves the pointer over the icons of the bar: the one under it has to grow, its neighbours have to
# make room, and all of it has to lie flat again afterwards. Uses the mouse, so not for a computer somebody works at.
param([string]$Exe = 'target/debug/smooth.exe', [double]$Growth = 2.0, [switch]$Full)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class D {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
}
'@
[void][D]::SetProcessDPIAware()
$pics = New-Item -ItemType Directory -Force pictures
$env:SMOOTH_HOME = Join-Path $env:RUNNER_TEMP "dock-$(Get-Random)"
New-Item -ItemType Directory -Force $env:SMOOTH_HOME | Out-Null
"[general]`nwelcomed = true`nupdates = false`n[bar]`norder = [`"pill`", `"apps`", `"status`"]`nleft = []`nright = []`ngrowth = $Growth`n[look]`nborder = `"clear`"`nanimations = `"on`"`n" | Set-Content "$env:SMOOTH_HOME\config.toml" -Encoding utf8NoBOM
# With -Full the right side reaches the edge of the screen, as on a bar with a lot on it, and the glass is liquid.
if ($Full) { "[general]`nwelcomed = true`nupdates = false`n[bar]`norder = [`"pill`", `"apps`", `"memory`", `"ai`"]`nleft = []`nright = [`"status`"]`ngrowth = $Growth`n[look]`nborder = `"clear`"`nanimations = `"on`"`nstyle = `"springy`"`n[extras]`nliquid_refract = 82`nglass_shine = 78`nliquid_tint = `"#38bdf8`"`nliquid_tint_strength = 21`nglow = true`nglow_strength = 5`n" | Set-Content "$env:SMOOTH_HOME\config.toml" -Encoding utf8NoBOM }
$tag = if ($Full) { 'full' } else { 'dock' }
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$deep = 110
# A plain dark ground, not in full screen or the bar would go, so that every bright spot belongs to the bar.
$form = Start-Process powershell -PassThru -ArgumentList '-NoProfile -WindowStyle Hidden -Command "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = ''Ground''; $f.BackColor = ''MidnightBlue''; $f.FormBorderStyle = ''None''; $f.StartPosition = ''Manual''; $f.Left = 0; $f.Top = 40; $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.Width = $s.Width; $f.Height = $s.Height - 44; $g = New-Object Windows.Forms.Form; $g.Text = ''Two''; $g.BackColor = ''DarkRed''; $g.Show(); [Windows.Forms.Application]::Run($f)"'
Start-Process notepad
Start-Sleep 6
[void][D]::SetCursorPos(20, 200)
Start-Process (Resolve-Path $Exe).Path -WindowStyle Hidden
Start-Sleep 12
function Shot($name) {
  $i = [Drawing.Bitmap]::new($b.Width, $deep); $g = [Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen(0, $b.Height - $deep, 0, 0, $i.Size); $g.Dispose()
  if ($name) { $i.Save("$pics\$tag-$name.png") }
  $i
}
# How many points differ (names and previews begin higher up than where this is asked), and between which columns.
function Differ($a, $c, $from, $to) {
  $n = 0; $left = 9999; $right = -1
  for ($x = 0; $x -lt $b.Width; $x += 2) { for ($y = $from; $y -lt $to; $y += 2) {
    $p = $a.GetPixel($x, $y); $q = $c.GetPixel($x, $y)
    if ([math]::Abs($p.R - $q.R) + [math]::Abs($p.G - $q.G) + [math]::Abs($p.B - $q.B) -gt 90) { $n++; $left = [math]::Min($left, $x); $right = [math]::Max($right, $x) }
  } }
  [pscustomobject]@{ N = $n; Left = $left; Right = $right }
}
$bad = 0
function See($what, $ok) { "{0}  {1}" -f $(if ($ok) { 'ok ' } else { 'BAD' }), $what; if (!$ok) { $script:bad++ } }
$y = $b.Height - 28
$flat = Shot 'flat'
# Where icons stand out of the bar when the pointer is there: that is where they are.
$found = @()
for ($x = 300; $x -lt $b.Width - 40; $x += 40) {
  [void][D]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 420
  $s = Shot "sweep-$x"; $d = Differ $flat $s ($deep - 60) ($deep - 53); $s.Dispose()
  if ($d.N -gt 12) { $found += [pscustomobject]@{ X = $x; N = $d.N; Left = $d.Left; Right = $d.Right } }
}
$found | Format-Table | Out-String
See 'icons grow out of the bar' ($found.Count -ge 3)
if ($found.Count) {
  $at = $found[[int]($found.Count / 2)].X
  [void][D]::SetCursorPos($at, $y); Start-Sleep 2; $up = Shot 'up'
  $d = Differ $flat $up ($deep - 60) ($deep - 53)
  See "what stands out is around the pointer: $($d.Left) to $($d.Right), pointer at $at" ($d.Left -lt $at + 30 -and $d.Right -gt $at - 30)
  # Up on the icon, above its island.
  [void][D]::SetCursorPos($at, $y - 34); Start-Sleep 1; $top = Shot 'top'
  $d = Differ $flat $top ($deep - 60) ($deep - 53)
  See 'it stays large while the pointer is on the part that stands out' ($d.N -gt 12)
  [void][D]::SetCursorPos(20, 200); Start-Sleep 3; $end = Shot 'end'
  $d = Differ $flat $end 0 $deep
  See "all of it lies flat again ($($d.N) points differ)" ($d.N -lt 60)
}
See 'Smooth still runs' ([bool](Get-Process smooth -ErrorAction SilentlyContinue))
Get-Content "$env:SMOOTH_HOME\crash.txt" -ErrorAction SilentlyContinue
& (Resolve-Path $Exe).Path --quit
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process
if (!$form.HasExited) { $form.Kill() }
Start-Sleep 2
if ($bad) { throw "$bad of them are wrong" }
