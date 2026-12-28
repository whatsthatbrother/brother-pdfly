# Installs Brother Pdfly with Brother Workly Office Setup the way a person does, by its own window, and checks what
# that leaves on the computer; then starts the app, times its menus and removes it again.
#
#   pwsh packaging/windows/check-setup.ps1 -Setup <setup.exe> -Out <folder for screenshots and report.txt>
#
# Meant for a throwaway Windows (a CI runner or a virtual machine): it installs and uninstalls for the current user.
param(
  [Parameter(Mandatory)] [string] $Setup,
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Mouse {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(120); mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(40); mouse_event(4,0,0,0,UIntPtr.Zero); }
}
'@
[void][Mouse]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$report = Join-Path $Out 'report.txt'
$script:failed = 0
function Note([string] $text) { Write-Output $text; Add-Content $report $text }
function Check([string] $what, [bool] $ok) { if (-not $ok) { $script:failed++ }; Note ("{0}  {1}" -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $what) }
function Shot([string] $name) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $bmp = [System.Drawing.Bitmap]::new($b.Width, $b.Height)
  $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save((Join-Path $Out "$name.png")); $g.Dispose(); $bmp.Dispose()
}
$auto = [System.Windows.Automation.AutomationElement]
function Window([int] $id, [int] $seconds) {
  $by = [System.Windows.Automation.PropertyCondition]::new($auto::ProcessIdProperty, $id)
  for ($i = 0; $i -lt $seconds * 2; $i++) {
    $w = $auto::RootElement.FindFirst('Children', $by); if ($w) { return $w }
    Start-Sleep -Milliseconds 500
  }
}
function Find($window, [string] $pattern, [int] $seconds) {
  $id = $window.Current.ProcessId; $handle = $window.Current.NativeWindowHandle
  for ($i = 0; $i -lt $seconds * 2; $i++) {
    # Asked for afresh each time: a window asked before it had set up its accessibility tree answers as empty for good.
    try { $window = $auto::FromHandle([IntPtr]$handle) } catch { $window = Window $id 1 }
    foreach ($e in $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) {
      try { if ($e.Current.Name -match $pattern) { return $e } } catch { }
    }
    Start-Sleep -Milliseconds 500
  }
}
# A small copy of a screenshot in the log itself.
function Picture([string] $shot) {
  $full = [System.Drawing.Image]::FromFile((Resolve-Path (Join-Path $Out "$shot.png")))
  $small = [System.Drawing.Bitmap]::new($full, 1000, [int](1000 * $full.Height / $full.Width)); $bytes = [System.IO.MemoryStream]::new()
  $small.Save($bytes, [System.Drawing.Imaging.ImageFormat]::Jpeg); $full.Dispose()
  Write-Output "PICTURE $shot"; [Convert]::ToBase64String($bytes.ToArray()) -split '(.{4000})' | Where-Object { $_ } | ForEach-Object { Write-Output "B64 $_" }
}
# What the check saw: the windows of a process, the names in one, and the picture.
function Explain([int] $id, $window, [string] $shot) {
  $by = [System.Windows.Automation.PropertyCondition]::new($auto::ProcessIdProperty, $id)
  foreach ($e in $auto::RootElement.FindAll('Children', $by)) { Note "window: '$($e.Current.Name)' $($e.Current.ClassName) $($e.Current.BoundingRectangle)" }
  foreach ($e in $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) { Note "  $($e.Current.ControlType.ProgrammaticName) '$($e.Current.Name)' $($e.Current.BoundingRectangle)" }
  Picture $shot
}
function Press($element) { $r = $element.Current.BoundingRectangle; [Mouse]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) }

# What one small movement of the pointer costs a window: processor time, and until the last of its pixels settles.
function Cost([string] $what, [int] $id, [int] $x, [int] $y) {
  [void][Mouse]::SetCursorPos($x, $y); Start-Sleep 2
  $before = (Get-Process -Id $id).TotalProcessorTime
  foreach ($n in 1..10) { [void][Mouse]::SetCursorPos($x + $n % 2, $y); Start-Sleep -Milliseconds 700 }
  Note ("{0}: one movement costs {1:n0} ms of processor time" -f $what, (((Get-Process -Id $id).TotalProcessorTime - $before).TotalMilliseconds / 10))
}
# When a spot on screen changes after the pointer jumps to `$x`, `$y` and settles there with one more pixel.
function Jump([string] $what, [int] $x0, [int] $y0, [int] $x, [int] $y, [int] $sx, [int] $sy) {
  $dot = [System.Drawing.Bitmap]::new(1, 1); $g = [System.Drawing.Graphics]::FromImage($dot)
  $look = { $g.CopyFromScreen([System.Drawing.Point]::new($sx, $sy), [System.Drawing.Point]::Empty, $dot.Size); $dot.GetPixel(0, 0).ToArgb() }
  $times = foreach ($n in 1..8) {
    [void][Mouse]::SetCursorPos($x0, $y0); Start-Sleep -Milliseconds 40; [void][Mouse]::SetCursorPos($x0 + 1, $y0); Start-Sleep 2
    $a = & $look; $t = [Diagnostics.Stopwatch]::StartNew()
    [void][Mouse]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 5; [void][Mouse]::SetCursorPos($x + 1, $y)
    while ((& $look) -eq $a -and $t.ElapsedMilliseconds -lt 3000) { }
    if ($t.ElapsedMilliseconds -lt 3000) { [int]$t.ElapsedMilliseconds } else { -1 }
  }
  Note "${what}: lights up after (ms) $($times -join ' ')"
}

$os = Get-CimInstance Win32_OperatingSystem
Note "Windows: $($os.Caption) $($os.Version); display: $((Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ', ')"
# How fast this computer is, since the timings below are made on whichever one the run was given.
Add-Type 'public static class Spin { public static double Ms() { var t = System.Diagnostics.Stopwatch.StartNew(); uint x = 1; for (int i = 0; i < 300000000; i++) x = x * 1664525u + 1013904223u; return t.Elapsed.TotalMilliseconds + (x == 0 ? 1 : 0); } }'
[void][Spin]::Ms()
Note "Processor: $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()); a fixed sum takes $([math]::Round([Spin]::Ms())) ms"
Note "Setup: $(Split-Path -Leaf $Setup), $([math]::Round((Get-Item $Setup).Length / 1MB)) MB"

$folder = Join-Path $env:LOCALAPPDATA 'Programs\Brother Workly Office\Brother Pdfly'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
function Installed { Get-ItemProperty $uninstall -ErrorAction SilentlyContinue | Where-Object DisplayName -like 'Brother Pdfly*' | Select-Object -First 1 }

# ---- Setup -------------------------------------------------------------------------------------
# Should a start show no controls all the same, it is reported and Setup is started again.
foreach ($try in 1..5) {
  $p = Start-Process $Setup -PassThru -RedirectStandardError (Join-Path $Out 'setup-stderr.txt')
  Start-Sleep 12 # a window asked while it still opens answers Windows as one without controls, for good
  $w = Window $p.Id 60
  if (-not $w) { break }
  Start-Sleep (2 * $try)
  $install = Find $w '^Install 1 app$' 10
  if ($install) { break }
  Note "note  start ${try}: the window came without controls for screen readers"
  if ($try -lt 5) { Stop-Process -Id $p.Id; Start-Sleep 2 }
}
Check 'Setup opens a window' ($null -ne $w)
if (-not $w) { Shot 'setup-0-none'; Note "Setup exited: $($p.HasExited) $($p.ExitCode)"; Get-Content (Join-Path $Out 'setup-stderr.txt') | ForEach-Object { Note $_ }; exit 1 }
Shot 'setup-1-choose'
Check 'Setup offers to install Brother Pdfly' ($null -ne $install)
if (-not $install) { Explain $p.Id $w 'setup-1-choose'; exit 1 }
$b = $install.Current.BoundingRectangle; $mid = [int]($b.Y + $b.Height / 2)
Cost 'Setup' $p.Id ([int]$b.X - 60) $mid
Jump "Setup's button" ([int]$b.X - 60) $mid ([int]($b.X + $b.Width / 2)) $mid ([int]$b.X + 14) $mid
$clock = [Diagnostics.Stopwatch]::StartNew()
Press $install
Start-Sleep 2; Shot 'setup-2-installing'
$done = Find $w "You're all set|The installation stopped" 300
$seconds = [math]::Round($clock.Elapsed.TotalSeconds)
Start-Sleep 1; Shot 'setup-3-done'
Check "Setup finishes the installation ($seconds s)" ($done -and $done.Current.Name -match 'all set')
if (-not ($done -and $done.Current.Name -match 'all set')) {
  $log = Join-Path $env:TEMP 'brother-workly-setup\pdfly-install.log'
  if (Test-Path $log) { Copy-Item $log $Out }
}
Check 'the app is in the per-user folder' (Test-Path (Join-Path $folder 'brother-pdfly.exe'))
Check 'the command-line tool is beside it' (Test-Path (Join-Path $folder 'brother-pdfly-cli.exe'))
$entry = Installed
Check "Windows lists it under Installed apps ($($entry.DisplayName) $($entry.DisplayVersion), $($entry.Publisher))" ($null -ne $entry)
Check 'the publisher is Diar Fazliu' ($entry.Publisher -eq 'Diar Fazliu')
$shell = New-Object -ComObject WScript.Shell
$desktop = Get-ChildItem ([Environment]::GetFolderPath('Desktop')) -Filter '*Pdfly*.lnk' -ErrorAction SilentlyContinue | Select-Object -First 1
$start = Get-ChildItem (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'), (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs') -Recurse -Filter '*Pdfly*.lnk' -ErrorAction SilentlyContinue | Select-Object -First 1
Check 'the Desktop shortcut works' ($desktop -and (Test-Path $shell.CreateShortcut($desktop.FullName).TargetPath -ErrorAction SilentlyContinue))
Check 'it is in the Start menu' ($null -ne $start)

# ---- The app, opened from Setup's last step ------------------------------------------------------
$launch = Find $w '^Launch' 10
if ($launch) { Press $launch }
$app = $null # the first one started: the others are its helpers
for ($i = 0; $i -lt 60 -and -not $app; $i++) { $app = Get-Process brother-pdfly -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1; Start-Sleep -Milliseconds 500 }
Check "Setup's Launch button starts the app" ($null -ne $app)
if (-not $p.HasExited) { Stop-Process -Id $p.Id }
if (-not $app) { $app = Start-Process (Join-Path $folder 'brother-pdfly.exe') -PassThru }
$aw = Window $app.Id 90
Check 'the app opens its window' ($null -ne $aw)
Start-Sleep 8
if ($aw) { [void][Mouse]::SetForegroundWindow([IntPtr]$aw.Current.NativeWindowHandle) }
Shot 'app-1-home'
Note "memory with nothing open: $([math]::Round((Get-Process -Id $app.Id).WorkingSet64 / 1MB)) MB"

# How long after the pointer reaches a menu row that row lights up on screen. On a runner without a graphics card the
# picture is drawn by the processor, so a real computer is faster than this.
$cpu0 = (Get-Process -Id $app.Id).TotalProcessorTime; Start-Sleep 3
Note ("nothing open: the app uses {0:n2} processors" -f (((Get-Process -Id $app.Id).TotalProcessorTime - $cpu0).TotalSeconds / 3))
$ar = $aw.Current.BoundingRectangle
Cost 'the app, nothing open' $app.Id ([int]($ar.X + $ar.Width / 2)) ([int]($ar.Y + 200))
$file = if ($aw) { Find $aw '^File$' 30 }
if ($file) {
  Press $file; Start-Sleep 1; Shot 'app-2-menu'
  $strip = [System.Drawing.Bitmap]::new(120, 1); $g = [System.Drawing.Graphics]::FromImage($strip)
  # A strip of the row is compared, since the highlight's rounded ends and the text take up part of it.
  function Row([int] $x, [int] $y) { $g.CopyFromScreen([System.Drawing.Point]::new($x, $y), [System.Drawing.Point]::Empty, $strip.Size); (0..11 | ForEach-Object { $strip.GetPixel($_ * 10, 0).ToArgb() }) -join ',' }
  function Busy([string] $what) {
    Start-Sleep 1
    $cpu = (Get-Process -Id $app.Id).TotalProcessorTime; $wall = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep 3
    Note ("{0}: the app uses {1:n2} processors" -f $what, (((Get-Process -Id $app.Id).TotalProcessorTime - $cpu).TotalMilliseconds / $wall.Elapsed.TotalMilliseconds))
  }
  # The pointer travels as a hand moves it, a few pixels at a time; the clock starts as it enters the row.
  function Times([string] $what, [string] $one, [string] $two) {
    $rects = foreach ($name in $one, $two) { $e = Find $aw $name 3; if (-not $e) { Note "menu timing, ${what}: '$name' not found"; return }; $e.Current.BoundingRectangle }
    $times = @(); $x = [int]$rects[0].X + 60; $at = [int]($rects[0].Y + $rects[0].Height / 2)
    for ($n = 1; $n -le 20; $n++) {
      $q = $rects[$n % 2]; $goal = [int]($q.Y + $q.Height / 2); $way = [math]::Sign($goal - $at)
      $edge = if ($way -gt 0) { [int]$q.Y + 1 } else { [int]($q.Y + $q.Height) - 1 }
      while (($edge - $at) * $way -gt 3) { $at += 3 * $way; [void][Mouse]::SetCursorPos($x, $at); Start-Sleep -Milliseconds 8 }
      $before = Row ([int]$q.X + 2) $goal
      $t = [Diagnostics.Stopwatch]::StartNew(); $seen = -1
      while ($t.ElapsedMilliseconds -lt 1500) {
        if ($at -ne $goal) { $at += $way * [math]::Min(3, [math]::Abs($goal - $at)); [void][Mouse]::SetCursorPos($x, $at) }
        if ((Row ([int]$q.X + 2) $goal) -ne $before) { $seen = [int]$t.Elapsed.TotalMilliseconds; break }
      }
      $times += $seen
      while ($at -ne $goal) { $at += $way * [math]::Min(3, [math]::Abs($goal - $at)); [void][Mouse]::SetCursorPos($x, $at); Start-Sleep -Milliseconds 8 }
      Start-Sleep -Milliseconds 300
    }
    Note ("menu timing, {0} (ms, -1 not seen): {1}" -f $what, ($times -join ' '))
  }
  $t = [Diagnostics.Stopwatch]::StartNew(); foreach ($n in 1..20) { [void](Row 200 200) }
  Note ("one look at the screen takes {0:n0} ms; {1} processors" -f ($t.Elapsed.TotalMilliseconds / 20), $env:NUMBER_OF_PROCESSORS)
  Busy 'menu open, pointer still'
  Cost 'the app, menu open' $app.Id ([int]$r.X + 60) ([int]$r.Bottom + 25)
  $one = (Find $aw '^Open(\.\.\.|…)$' 3).Current.BoundingRectangle; $two = (Find $aw '^Pin folder' 3).Current.BoundingRectangle
  Jump 'a menu row' ([int]$one.X + 60) ([int]($one.Y + $one.Height / 2)) ([int]$two.X + 60) ([int]($two.Y + $two.Height / 2)) ([int]$two.X + 3) ([int]($two.Y + $two.Height / 2))
  Times 'plain rows' '^Open(\.\.\.|…)$' '^Pin folder'
  Shot 'app-4-plain'
  Times 'row with a submenu' '^Pin folder' '^Create$'
  Shot 'app-3-hover'
} else { Note 'menu timing: the File menu was not found' }

foreach ($shot in 'setup-1-choose', 'setup-3-done', 'app-1-home', 'app-2-menu', 'app-3-hover', 'app-4-plain') { if (Test-Path (Join-Path $Out "$shot.png")) { Picture $shot } }

# ---- A file is tried in a process of its own before it opens (#7191) ------------------------------
# The program started again as the helper: one PDF on its input, an answer on its output, no window. The times are
# what a reader waits longer for a file.
# Release 0.26.0, tested by its online setup, has no helper yet and would open its window instead.
if ($Setup -notmatch '-online' -or [version]$entry.DisplayVersion -gt [version]'0.26.0') {
  $objects = '<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>', '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] >>'
  $pdf = "%PDF-1.7`n"; $at = @()
  foreach ($o in $objects) { $at += $pdf.Length; $pdf += "$($at.Count) 0 obj`n$o`nendobj`n" }
  $xref = $pdf.Length; $pdf += "xref`n0 4`n0000000000 65535 f `n"
  foreach ($a in $at) { $pdf += "{0:D10} 00000 n `n" -f $a }
  $pdf += "trailer`n<< /Size 4 /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n"
  $request = [byte[]]::new(7) + [System.Text.Encoding]::ASCII.GetBytes($pdf)
  $times = @(); $answer = ''
  foreach ($i in 1..5) {
    $how = [System.Diagnostics.ProcessStartInfo]::new((Join-Path $folder 'brother-pdfly.exe'), '--try-file')
    $how.UseShellExecute = $false; $how.RedirectStandardInput = $true; $how.RedirectStandardOutput = $true
    $clock = [Diagnostics.Stopwatch]::StartNew(); $helper = [System.Diagnostics.Process]::Start($how)
    $helper.StandardInput.BaseStream.Write($request, 0, $request.Length); $helper.StandardInput.Close()
    if (-not $helper.WaitForExit(20000)) { $helper.Kill(); $answer = 'none in 20 s'; break }
    $times += $clock.ElapsedMilliseconds; $answer = ($helper.StandardOutput.ReadToEnd() -split "`r?`n" | Where-Object { $_ }) -join ', '
  }
  Check "the helper tries a file ($answer)" ($answer -eq 'trial: begun, trial: done')
  Note "trying a small file takes $($times -join ', ') ms"

  # Pages are drawn by a helper that stays. When it ends, the window goes on and another one draws.
  function Drawing { @(Get-CimInstance Win32_Process -Filter "Name='brother-pdfly.exe'" | Where-Object { $_.CommandLine -match '--draw-pages' } | ForEach-Object { $_.ProcessId }) }
  Stop-Process -Name brother-pdfly -Force -ErrorAction SilentlyContinue; Start-Sleep 2
  Check 'the helpers end with the app' ((Drawing).Count -eq 0)
  $page = Join-Path ([System.IO.Path]::GetTempPath()) 'helper-check.pdf'; [System.IO.File]::WriteAllText($page, $pdf)
  $reader = Start-Process (Join-Path $folder 'brother-pdfly.exe') -ArgumentList "`"$page`"" -PassThru
  $rw = Window $reader.Id 90; Start-Sleep 8
  $first = Drawing; Check "a helper draws the pages ($($first.Count))" ($first.Count -ge 1)
  $first | ForEach-Object { Stop-Process -Id $_ -Force }; Start-Sleep 2
  if ($rw) { [void][Mouse]::SetForegroundWindow([IntPtr]$rw.Current.NativeWindowHandle) }
  [System.Windows.Forms.SendKeys]::SendWait('^{+}'); Start-Sleep 5; Shot 'app-5-helper-ended'
  $second = Drawing | Where-Object { $first -notcontains $_ }
  Check 'the window stays when that helper ends' (-not $reader.HasExited)
  Check 'and another helper draws' (@($second).Count -ge 1)
  Stop-Process -Id $reader.Id -Force -ErrorAction SilentlyContinue; Start-Sleep 2
}

if (Test-Path (Join-Path $Out 'app-5-helper-ended.png')) { Picture 'app-5-helper-ended' }

# ---- Update --------------------------------------------------------------------------------------
# The app told it is 0.1.0 must find the newest release on GitHub, install it over itself once it has closed, for the
# same person and in the same folder, and start again.
# Windows Installer refuses an older version over a newer one, so a build ahead of the newest release can't take it.
$newest = try { ((Invoke-WebRequest 'https://github.com/whatsthatbrother/brother-pdfly/releases/latest').BaseResponse.RequestMessage.RequestUri.Segments[-1]).TrimStart('v') } catch { '0.0.0' }
if ([version]$newest -lt [version]$entry.DisplayVersion) { Note "update not tried: the newest release, $newest, is older than this $($entry.DisplayVersion)" } else {
Stop-Process -Name brother-pdfly -Force -ErrorAction SilentlyContinue; Start-Sleep 2
$exe = Join-Path $folder 'brother-pdfly.exe'; $old = (Get-FileHash $exe).Hash; $before = Installed
$env:BROTHER_PDFLY_PRETEND_VERSION = '0.1.0'
$app = Start-Process $exe -PassThru
$env:BROTHER_PDFLY_PRETEND_VERSION = $null
Start-Sleep 15; $aw = Window $app.Id 60
$offer = if ($aw) { Find $aw '^Update and Restart$' 60 }
Shot 'update-1-offer'
Check 'the app offers the newest release by itself' ($null -ne $offer)
if ($offer) {
  $clock = [Diagnostics.Stopwatch]::StartNew(); Press $offer; Start-Sleep 4; Shot 'update-2-working'
  $again = $null
  for ($i = 0; $i -lt 180 -and -not $again; $i++) {
    if ($i -eq 60) { Shot 'update-3-a-minute-later' }
    if ($app.HasExited) { $again = Get-Process brother-pdfly -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Sort-Object StartTime | Select-Object -First 1 }
    Start-Sleep 1
  }
  Check "the app closes, installs it and starts again ($([math]::Round($clock.Elapsed.TotalSeconds)) s)" ($null -ne $again)
  Start-Sleep 12; Shot 'update-4-after'
  $after = Installed; $new = (Get-FileHash $exe).Hash
  Note "program before $($old.Substring(0, 12)), after $($new.Substring(0, 12)); product $($before.PSChildName) -> $($after.PSChildName)"
  Check 'the program in the folder is another one' ($new -ne $old -or $before.PSChildName -eq $after.PSChildName)
  # Not by where the uninstall entry is: Windows puts a person's own installation in HKLM too when UAC is off, as here.
  $mine = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\brother-pdfly.exe' -ErrorAction SilentlyContinue).'(default)'
  $everyones = Test-Path 'HKLM:\Software\Microsoft\Windows\CurrentVersion\App Paths\brother-pdfly.exe'
  $count = @(Get-ItemProperty $uninstall -ErrorAction SilentlyContinue | Where-Object DisplayName -like 'Brother Pdfly*').Count
  Check "it is installed once, for this person ($count listed, $mine)" ($count -eq 1 -and $mine -eq $exe -and -not $everyones)
  $entry = $after
}
}
$log = Join-Path $env:LOCALAPPDATA 'Brother Pdfly\logs\self-update-error.txt'
if (Test-Path $log) { Note "update error: $(Get-Content $log -Raw)" }
foreach ($shot in 'update-1-offer', 'update-2-working', 'update-3-a-minute-later', 'update-4-after') { if (Test-Path (Join-Path $Out "$shot.png")) { Picture $shot } }

# ---- Removal -------------------------------------------------------------------------------------
Stop-Process -Name brother-pdfly -Force -ErrorAction SilentlyContinue
if ($entry) {
  $u = Start-Process msiexec -ArgumentList "/x $($entry.PSChildName) /qn /norestart" -Wait -PassThru
  Check "it uninstalls (code $($u.ExitCode))" ($u.ExitCode -in 0, 3010)
  Check 'and leaves no program files' (-not (Test-Path (Join-Path $folder 'brother-pdfly.exe')))
}
Note "$($script:failed) checks failed"
exit [int]($script:failed -gt 0)
