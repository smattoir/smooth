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
"[general]`nwelcomed = true`nupdates = false`n[look]`nanimations = `"on`"`nborder = `"clear`"`n[extras]`noutline = `"glass`"`n" | Set-Content "$env:SMOOTH_HOME\config.toml" -Encoding utf8NoBOM
$exe = (Resolve-Path target/debug/smooth.exe).Path
$bad = 0; $b = $null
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


# As a copy that stays has it: only then the menu of Explorer gets an entry.
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Smooth -Value "`"$exe`""
$files = New-Item -ItemType Directory -Force (Join-Path $env:RUNNER_TEMP 'convert me')
foreach ($n in 'one', 'two') {
  $i = [Drawing.Bitmap]::new(640, 360); $g = [Drawing.Graphics]::FromImage($i); $g.Clear('SteelBlue'); $i.Save("$files\$n.png"); $g.Dispose(); $i.Dispose()
}
function Say($t) { foreach ($c in $t.ToUpper().ToCharArray()) { [U]::Keys([byte]$c); Start-Sleep -Milliseconds 40 } }
function Desk { (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper }
$cx = [int]($b.Width / 2); $cy = [int]($b.Height / 2)
$before = Desk
Start-Process $exe -WindowStyle Hidden
Start-Sleep 12
[U]::Keys(0x5B); Start-Sleep 2; Say 'wallpapers'; Start-Sleep 2; Shot 'walls-1-start'
[U]::Keys(0x0D); Start-Sleep 14; Shot 'walls-2-everything'
# The field has the keyboard already.
Say 'forest'; Start-Sleep 14; Shot 'walls-3-forest'
See 'a list of what was found is kept' ((Get-Content "$env:SMOOTH_HOME\wallpapers\list-words.json" -Raw) -match '"words":"forest"')
$found = (Get-Content "$env:SMOOTH_HOME\wallpapers\list-words.json" -Raw | ConvertFrom-Json).pictures.id
"Found: $($found -join ' ')"
See 'from several banks' (@($found | ForEach-Object { $_.Substring(0, 3) } | Sort-Object -Unique).Count -gt 1)
[U]::Click($cx, $cy - 80); Start-Sleep 15; Shot 'walls-4-chosen'
See "it is on the desktop: $(Desk)" ((Desk) -ne $before -and (Desk) -like "$env:SMOOTH_HOME*")
[U]::Keys(0x1B); Start-Sleep 2; Shot 'walls-5-desktop'
$k = 'HKCU:\Software\Classes\SystemFileAssociations\.png\shell\SmoothOpaline'
See "the menu of Explorer has it: $((Get-ItemProperty $k -ErrorAction SilentlyContinue).MUIVerb)" (Test-Path "$k\command")
# As Explorer does it, for each file on its own.
$folder = (New-Object -ComObject Shell.Application).NameSpace("$files")
foreach ($n in 'one', 'two') { $folder.ParseName("$n.png").InvokeVerb('SmoothOpaline') }
Start-Sleep 5; Shot 'walls-6-convert'
[U]::Click($cx - 160, $cy - 5); Start-Sleep 6; Shot 'walls-7-converted'
See "converted: $((Get-ChildItem $files).Name -join ', ')" (@(Get-ChildItem $files -Filter *.jpg).Count -ge 2)
Start-Process $exe -ArgumentList '--quit' -Wait
exit $bad
