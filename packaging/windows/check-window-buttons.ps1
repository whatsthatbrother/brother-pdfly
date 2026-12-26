# Uses the window's own buttons the way a person does and checks what the window does: minimize, maximize, restore and
# close, a double click on the title bar, and that a lit button goes dark again once the pointer has left it.
#
#   powershell packaging/windows/check-window-buttons.ps1 -Portable <portable.zip> -Out <folder for pictures and report.txt>
#
# Meant for a throwaway Windows: it moves the pointer.
param([Parameter(Mandatory)] [string] $Portable, [Parameter(Mandatory)] [string] $Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static void Click() { mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(40); mouse_event(4,0,0,0,UIntPtr.Zero); }
  public static int Hit(IntPtr h, int x, int y) { return (int)SendMessage(h, 0x84, IntPtr.Zero, (IntPtr)((y << 16) | (x & 0xffff))); }
}
'@
[void][Win]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path; $report = Join-Path $Out 'report.txt'; $script:failed = 0
function Note([string] $text) { Write-Output $text; Add-Content $report $text }
function Check([string] $what, [bool] $ok) { if (-not $ok) { $script:failed++ }; Note ("{0}  {1}" -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $what) }
$dir = Join-Path $env:TEMP 'window-buttons'
Expand-Archive $Portable $dir -Force
$exe = Get-ChildItem $dir -Recurse -Filter 'brother-pdfly.exe' | Select-Object -First 1
$app = Start-Process $exe.FullName -PassThru
for ($i = 0; $i -lt 120; $i++) { $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break }; Start-Sleep -Milliseconds 500 }
$h = $app.MainWindowHandle
Check 'the app opens its window' ($h -ne 0)
Start-Sleep 12; [void][Win]::SetForegroundWindow($h); Start-Sleep 1
function Bounds { $r = New-Object Win+Rect; [void][Win]::GetWindowRect($h, [ref]$r); $r }
function Text($r) { "$($r.Left),$($r.Top) to $($r.Right),$($r.Bottom)" }
function Shown([string] $name, [int] $x, [int] $y, [int] $w, [int] $t) {
  $b = [System.Drawing.Bitmap]::new($w, $t); $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $g.Dispose(); $b.Save((Join-Path $Out "$name.png"))
  $s = [System.IO.MemoryStream]::new(); $b.Save($s, [System.Drawing.Imaging.ImageFormat]::Png)
  Write-Output "PICTURE $name"; [Convert]::ToBase64String($s.ToArray()) -split '(.{4000})' | Where-Object { $_ } | ForEach-Object { Write-Output "B64 $_" }
}
# The middle of the named button, from the accessibility tree.
function Button([string] $pattern) {
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
  foreach ($e in $root.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) {
    try { if ($e.Current.Name -match $pattern) { $r = $e.Current.BoundingRectangle; return [pscustomobject]@{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); Rect = "$([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)" } } } catch { }
  }
}
function Corner([string] $name) { $r = Bounds; Shown $name ([math]::Max(0, $r.Right - 330)) ([math]::Max(0, $r.Top)) 330 60 }
function Rest { $r = Bounds; [void][Win]::SetCursorPos($r.Left + 300, $r.Top + 400); Start-Sleep 1 }
$work = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Note "screen $($screen.Width)x$($screen.Height), work area $($work.Width)x$($work.Height), window $(Text (Bounds))"

function Tour([string] $state, [string] $middle) {
  Rest; Corner "$state-rest"
  foreach ($one in 'Minimize', $middle, 'Close') {
    $b = Button "^$one$"
    Check "${state}: there is a $one button ($($b.Rect))" ($null -ne $b)
    if (-not $b) { continue }
    [void][Win]::SetCursorPos($b.X, $b.Y); Start-Sleep -Milliseconds 700
    Corner "$state-over-$($one -replace '\W')"
    Note "  Windows takes a press there for $([Win]::Hit($h, $b.X, $b.Y)) (8 minimize, 9 maximize, 20 close, 1 the app's own)"
  }
  Rest; Corner "$state-left"
}
Tour 'normal' 'Maximize'
$before = Bounds
$b = Button '^Maximize$'; [void][Win]::SetCursorPos($b.X, $b.Y); Start-Sleep -Milliseconds 500; [Win]::Click(); Start-Sleep 2
$r = Bounds; $c = New-Object Win+Rect; [void][Win]::GetClientRect($h, [ref]$c)
Check "Maximize maximizes ($(Text $r), inside $($c.Right)x$($c.Bottom))" ([Win]::IsZoomed($h))
Check 'the maximized window leaves the taskbar free and hides nothing' ($r.Bottom -le $work.Bottom + 8 -and [math]::Abs($c.Right - $work.Width) -le 1 -and [math]::Abs($c.Bottom - $work.Height) -le 1)
Corner 'maximized-pointer-still'
Tour 'maximized' 'Restore.*'
# The corner of the screen belongs to Close.
$hit = [Win]::Hit($h, $screen.Width - 1, 0); Note "the corner of the screen is $hit"
$b = Button '^Restore.*$'; if ($b) { [void][Win]::SetCursorPos($b.X, $b.Y); Start-Sleep -Milliseconds 500; [Win]::Click(); Start-Sleep 2 }
$r = Bounds
Check "Restore puts it back ($(Text $r), was $(Text $before))" (-not [Win]::IsZoomed($h) -and [math]::Abs($r.Left - $before.Left) -le 1 -and [math]::Abs($r.Right - $before.Right) -le 1 -and [math]::Abs($r.Bottom - $before.Bottom) -le 1)
Corner 'restored-pointer-still'
Rest; Corner 'restored-left'
$b = Button '^Minimize$'; [void][Win]::SetCursorPos($b.X, $b.Y); Start-Sleep -Milliseconds 500; [Win]::Click(); Start-Sleep 2
Check 'Minimize minimizes' ([Win]::IsIconic($h))
[void][Win]::SetCursorPos(200, 300); [void][Win]::ShowWindow($h, 9); Start-Sleep 2
$r = Bounds
Check "it comes back as it was ($(Text $r))" (-not [Win]::IsIconic($h) -and [math]::Abs($r.Right - $before.Right) -le 1 -and [math]::Abs($r.Bottom - $before.Bottom) -le 1)
Corner 'back-from-minimized'
# The empty part of the bar.
$free = ([int]$r.Left + [int]$r.Right) / 2; [void][Win]::SetCursorPos($free, $r.Top + 20); Start-Sleep -Milliseconds 400
[Win]::Click(); Start-Sleep -Milliseconds 80; [Win]::Click(); Start-Sleep 2
Check 'a double click on the bar maximizes' ([Win]::IsZoomed($h))
[Win]::Click(); Start-Sleep -Milliseconds 80; [Win]::Click(); Start-Sleep 2
Check 'and another restores' (-not [Win]::IsZoomed($h))
Rest; Corner 'after-double-clicks'
$b = Button '^Close$'; [void][Win]::SetCursorPos($b.X, $b.Y); Start-Sleep -Milliseconds 500; [Win]::Click()
Check 'Close closes the app' ($app.WaitForExit(15000))
if (-not $app.HasExited) { $app.Kill() }
Note "$($script:failed) checks failed"
exit [int]($script:failed -gt 0)
