# See .github/workflows/panels.yml. Uses the mouse and the keyboard, so not for a computer somebody works at.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class U {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rr, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  public static string Class(IntPtr h) { var b = new StringBuilder(200); GetClassNameW(h, b, 200); return b.ToString(); }
  public static string Title(IntPtr h) { var b = new StringBuilder(200); GetWindowTextW(h, b, 200); return b.ToString(); }
  // From the front to the back.
  public static List<IntPtr> All() { var v = new List<IntPtr>(); EnumWindows((h, l) => { if (IsWindowVisible(h)) v.Add(h); return true; }, IntPtr.Zero); return v; }
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(80); mouse_event(2, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(40); mouse_event(4, 0, 0, 0, IntPtr.Zero); }
  public static void Wheel(int d) { mouse_event(0x800, 0, 0, d, IntPtr.Zero); }
  public static void Keys(params byte[] k) { foreach (var b in k) { keybd_event(b, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(60); } Array.Reverse(k); foreach (var b in k) { keybd_event(b, 0, 2, IntPtr.Zero); System.Threading.Thread.Sleep(30); } }
}
'@
[void][U]::SetProcessDPIAware()
$pics = New-Item -ItemType Directory -Force pictures
$env:SMOOTH_HOME = Join-Path $env:RUNNER_TEMP 'smooth'
New-Item -ItemType Directory -Force $env:SMOOTH_HOME | Out-Null
"[general]`nwelcomed = true`nupdates = false`n[look]`nborder = `"clear`"`n[extras]`noutline = `"glass`"`n" | Set-Content "$env:SMOOTH_HOME\config.toml" -Encoding utf8NoBOM
$exe = (Resolve-Path target/debug/smooth.exe).Path
$bad = 0
function Shot($name) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = [Drawing.Bitmap]::new($b.Width, $b.Height); $g = [Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $i.Save("$pics\$name.png"); $g.Dispose(); $i.Dispose()
}
function Panel { [U]::All() | Where-Object { [U]::Class($_) -eq 'SmoothPanel' } | Select-Object -First 1 }
function Front { $h = [U]::GetForegroundWindow(); "$([U]::Class($h)) '$([U]::Title($h))'" }
function See($what, $ok) { "{0}  {1}   (in front: {2})" -f $(if ($ok) { 'ok ' } else { 'BAD' }), $what, (Front); if (!$ok) { $script:bad++ } }
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
"Screen $($b.Width) x $($b.Height)"

$form = Start-Process powershell -PassThru -ArgumentList '-NoProfile -WindowStyle Hidden -Command "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = ''Other''; $f.StartPosition = ''Manual''; $f.Left = 0; $f.Top = 0; $f.Width = 420; $f.Height = 700; $f.BackColor = ''SeaGreen''; [Windows.Forms.Application]::Run($f)"'
Start-Sleep 6
Start-Process $exe -WindowStyle Hidden
Start-Sleep 12
Start-Process $exe -WindowStyle Hidden
Start-Sleep 3
Shot '1-settings'
See 'settings are open and no window of their own is there' (!(Panel))
$cx = [int]($b.Width / 2); $cy = [int]($b.Height / 2)
[U]::SetCursorPos($cx + 100, $cy); Start-Sleep 1
1..4 | ForEach-Object { [U]::Wheel(-120); Start-Sleep -Milliseconds 150 }
Start-Sleep 1; Shot '2-scrolled'

[U]::Click(30, 300); Start-Sleep 2; Shot '3-other-in-front'
$p = Panel
See 'the settings have a window of their own' ([bool]$p)
if ($p) {
  $all = [U]::All(); $o = $all | Where-Object { [U]::Title($_) -eq 'Other' } | Select-Object -First 1
  See 'it is behind the other one' ($all.IndexOf($p) -gt $all.IndexOf($o))
  See 'it has a name' ([U]::Title($p).Length -gt 0)
  $r = New-Object U+R; [void][U]::GetWindowRect($p, [ref]$r); "Its place: $($r.L),$($r.T) to $($r.Rr),$($r.B)"
  Shot '4-half-covered'
  [U]::Click($r.Rr - 40, $r.B - 30); Start-Sleep 2; Shot '5-back-by-click'
  See 'a click brings them back' (!(Panel))
}
[U]::Click(30, 300); Start-Sleep 2
See 'away again' ([bool](Panel))
[U]::Keys(0x12, 0x5A); Start-Sleep 2; Shot '6-back-by-alt-z'
See 'Alt+Z brings them back' (!(Panel))
[U]::Click(30, 300); Start-Sleep 2
[U]::Keys(0x12, 0x09); Start-Sleep 2; Shot '7-back-by-alt-tab'
See 'Alt+Tab brings them back' (!(Panel))
# Extras on the left, and the button for the themes in it. The panel is 880 x 620, in the middle of the screen.
$l = $r.L; $t = $r.T
[U]::Click($l + 87, $t + 556); Start-Sleep 2
[U]::Click($l + 802, $t + 405); Start-Sleep 3; Shot '8-themes'
[U]::Click(30, 300); Start-Sleep 2; Shot '9-themes-behind'
$p = Panel
See "the themes are a window too: $(if ($p) { [U]::Title($p) })" ($p -and [U]::Title($p) -eq 'Themes')
[U]::Keys(0x12, 0x5A); Start-Sleep 2; Shot '10-themes-back'
See 'Alt+Z brings them back' (!(Panel))
[U]::Click(30, 300); Start-Sleep 2
$p = Panel; if ($p) { [void][U]::PostMessageW($p, 0x10, 0, 0); Start-Sleep 1 }
See 'it can be closed like a window' (!(Panel))
# The key for a louder volume, with another window in front. A second one follows at once, as from a wheel.
[U]::Click(30, 300); Start-Sleep 1
[U]::Keys(0xAF); [U]::Keys(0xAF); Start-Sleep -Milliseconds 500; Shot '11-volume'
Start-Sleep 3; Shot '12-volume-gone'
# The same while wide previews are open: three windows of one program, and the pointer on its icon.
$more = 1..2 | ForEach-Object { Start-Process powershell -PassThru -ArgumentList '-NoProfile -WindowStyle Hidden -Command "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = ''More''; [Windows.Forms.Application]::Run($f)"' }
Start-Sleep 6
[U]::SetCursorPos(856, 700); Start-Sleep -Milliseconds 300; [U]::SetCursorPos(856, 738); Start-Sleep 2
[U]::Keys(0xAF); Start-Sleep -Milliseconds 600; Shot '13-volume-and-previews'
$more | Where-Object { !$_.HasExited } | ForEach-Object { $_.Kill() }
See 'Smooth still runs' ([bool](Get-Process smooth -ErrorAction SilentlyContinue))
Get-Content "$env:SMOOTH_HOME\crash.txt" -ErrorAction SilentlyContinue
& $exe --quit
if (!$form.HasExited) { $form.Kill() }
if ($bad) { throw "$bad of them are wrong" }
