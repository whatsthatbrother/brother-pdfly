# Installs the Microsoft Store package the way the Store does, with a certificate made for this computer in place of
# the Store's, and checks what a person gets; then removes it.
#
#   powershell packaging/windows/check-store-package.ps1 -Package <store package.msix> -Out <folder for screenshots and report.txt>
#
# In Windows PowerShell 5.1: the certificate and package commands are at home there, and PowerShell 7 only borrows them.
#
# Meant for a throwaway Windows, as an administrator: it trusts a certificate and installs the app.
param([Parameter(Mandatory)] [string] $Package, [Parameter(Mandatory)] [string] $Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms, System.IO.Compression.FileSystem
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path; $report = Join-Path $Out 'report.txt'; $script:failed = 0
function Note([string] $text) { Write-Output $text; Add-Content $report $text }
function Check([string] $what, [bool] $ok) { if (-not $ok) { $script:failed++ }; Note ("{0}  {1}" -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $what) }
function Shot([string] $name) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $bmp = [System.Drawing.Bitmap]::new($b.Width, $b.Height); $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $bmp.Save((Join-Path $Out "$name.png")); $g.Dispose(); $bmp.Dispose()
}
function Wait-For([int] $seconds, [scriptblock] $what) {
  for ($i = 0; $i -lt $seconds * 2; $i++) { $v = & $what; if ($v) { return $v }; Start-Sleep -Milliseconds 500 }
}
# A program's output, errors too, which Windows PowerShell would otherwise take for its own.
function Said([string] $exe, [string[]] $arguments) { $ErrorActionPreference = 'Continue'; & $exe @arguments 2>&1 | Out-String }
function App { Get-Process brother-pdfly -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1 }

# ---- a signature Windows accepts here
$zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path $Package).Path)
$reader = [System.IO.StreamReader]::new($zip.GetEntry('AppxManifest.xml').Open()); [xml] $manifest = $reader.ReadToEnd(); $reader.Dispose(); $zip.Dispose()
$identity = $manifest.Package.Identity
$cert = New-SelfSignedCertificate -Type Custom -Subject $identity.Publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
  -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
$cer = Join-Path $env:TEMP 'pdfly-check.cer'; Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate $cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signed = Join-Path $env:TEMP 'pdfly-check.msix'; Copy-Item $Package $signed -Force
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
$said = Said $signtool.FullName 'sign', '/fd', 'SHA256', '/sha1', $cert.Thumbprint, $signed
if ($LASTEXITCODE -ne 0) { throw "signing the test copy failed ($LASTEXITCODE): $said" }

# ---- installing
$roaming = Join-Path $env:APPDATA 'Brother Pdfly'
$hadSettings = Test-Path $roaming
Add-AppxPackage $signed
$got = Get-AppxPackage $identity.Name
Check "Windows installs it ($($got.PackageFullName))" ($null -ne $got)
if (-not $got) { exit 1 }
Check "the version is $($identity.Version)" ($got.Version -eq $identity.Version)
Check 'it is in the Start menu' ([bool](Get-StartApps | Where-Object AppID -eq "$($got.PackageFamilyName)!Pdfly"))

# ---- the command-line tool, by its name
$alias = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\brother-pdfly-cli.exe'
Check 'the command-line tool has its name in every terminal' (Test-Path $alias)
$said = Said $alias '--version'
Check "it runs ($($said.Trim()))" ($LASTEXITCODE -eq 0 -and $said -match 'Pdfly')
$dir = Join-Path $env:USERPROFILE 'Documents\store-check'; New-Item -ItemType Directory -Force $dir | Out-Null
$steps = @(@{ tool = 'doc_create'; args = @{ from = 'text'; text = 'Written by the Store package' } }, @{ tool = 'doc_save'; args = @{ doc = 1; path = 'store check.pdf' } })
ConvertTo-Json $steps -Depth 5 | Set-Content (Join-Path $dir 'steps.json')
Write-Output (Said $alias 'run', '--script', (Join-Path $dir 'steps.json'), '--root', $dir)
$pdf = Join-Path $dir 'store check.pdf'
Check 'a file it saves in Documents is there for every program' ((Test-Path $pdf) -and (Get-Item $pdf).Length -gt 0)

# ---- the window
Start-Process "shell:AppsFolder\$($got.PackageFamilyName)!Pdfly"
$app = Wait-For 90 { App }
Check 'it starts from the Start menu and opens its window' ($null -ne $app)
if ($app) {
  Start-Sleep 12; Shot 'store-1-home'
  Check "it runs from the package ($($app.Path))" ($app.Path -like '*\WindowsApps\*')
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
  $names = foreach ($e in $root.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) { try { $e.Current.Name } catch { } }
  Check 'it offers no update of its own' (-not ($names -match '^Update and Restart$'))
}
Check 'it is still open' ($null -ne (App))
# As Explorer opens a PDF with it: by the name Windows gave the package's PDF entry.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Opens {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Info {
    public int size; public uint mask; public IntPtr window; public string verb, file, parameters, directory; public int show; public IntPtr instance, ids;
    public string type; public IntPtr key; public uint hotkey; public IntPtr icon, process;
  }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool ShellExecuteExW(ref Info info);
  // 0x401: the program by its entry's name, and no message box when it can't start.
  public static string File(string type, string path, string verb) {
    var info = new Info { mask = 0x401, verb = verb, file = path, type = type, show = 1 }; info.size = Marshal.SizeOf(info);
    return ShellExecuteExW(ref info) ? "started" : "error " + Marshal.GetLastWin32Error();
  }
}
'@
$ids = @((Get-Item 'HKCU:\Software\Classes\.pdf\OpenWithProgids' -ErrorAction SilentlyContinue).Property -match '^AppX')
Check "Windows offers it for PDF files ($($ids -join ', '))" ($ids.Count -eq 1)
$first = (App).Id
$how = [Opens]::File("$ids", $pdf, 'open')
$title = Wait-For 60 { $a = App; if ($a -and $a.MainWindowTitle -like '*store check*') { $a.MainWindowTitle } }
Start-Sleep 3; Shot 'store-2-document'
$windows = @(Get-Process brother-pdfly -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0)
Note "the file: $how; the first window was process $first; $(@(Get-Process brother-pdfly -ErrorAction SilentlyContinue).Count) processes, windows: $(($windows | ForEach-Object MainWindowTitle) -join ' / ')"
Get-CimInstance Win32_Process -Filter "Name = 'brother-pdfly.exe'" | ForEach-Object { Note "  $($_.ProcessId) $($_.CommandLine)" }
Check "a PDF opens in the window that is open ($title)" ([bool]$title -and $windows.Count -eq 1)

[void][Opens]::File("$ids", $pdf, 'combine'); Start-Sleep 12; Shot 'store-3-combine'
Check 'Combine files, from the menu of a PDF, goes to that window too' (@(Get-CimInstance Win32_Process -Filter "Name='brother-pdfly.exe'" | Where-Object { $_.CommandLine -notmatch '--(draw-pages|try-file)' }).Count -eq 1)
$ErrorActionPreference = 'Continue'
$printed = powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'check-printing.ps1') -Cli $alias 2>&1 | Out-String
Check 'it prints' ($LASTEXITCODE -eq 0)
if ($LASTEXITCODE -ne 0) { Write-Output $printed }
$ErrorActionPreference = 'Stop'

# ---- closing: settings stay in the package, and go with it
Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Level = 1, 2; StartTime = (Get-Date).AddMinutes(-10) } -ErrorAction SilentlyContinue |
  Where-Object Message -like '*pdfly*' | Select-Object -First 4 | ForEach-Object { Note "event: $(($_.Message -split "`n" | Select-Object -First 8) -join ' ')" }
Get-ChildItem (Join-Path $env:LOCALAPPDATA "Packages\$($got.PackageFamilyName)") -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { Write-Output "KEPT $($_.FullName) $($_.Length)" }
Get-ChildItem (Join-Path $env:LOCALAPPDATA "Packages\$($got.PackageFamilyName)") -Recurse -File -Filter '*.log' -ErrorAction SilentlyContinue | ForEach-Object { Get-Content $_.FullName -Tail 25 | ForEach-Object { Write-Output "LOG $_" } }
foreach ($shot in 'store-1-home', 'store-2-document', 'store-3-combine') {
  if (-not (Test-Path (Join-Path $Out "$shot.png"))) { continue }
  $full = [System.Drawing.Image]::FromFile((Join-Path $Out "$shot.png")); $small = [System.Drawing.Bitmap]::new($full, 1000, [int](1000 * $full.Height / $full.Width))
  $bytes = [System.IO.MemoryStream]::new(); $small.Save($bytes, [System.Drawing.Imaging.ImageFormat]::Jpeg); $full.Dispose()
  Write-Output "PICTURE $shot"; [Convert]::ToBase64String($bytes.ToArray()) -split '(.{4000})' | Where-Object { $_ } | ForEach-Object { Write-Output "B64 $_" }
}
$private = Join-Path $env:LOCALAPPDATA "Packages\$($got.PackageFamilyName)"
$app = App; if ($app) { [void]$app.CloseMainWindow(); [void](Wait-For 20 { -not (App) }) }
Stop-Process -Name brother-pdfly -Force -ErrorAction SilentlyContinue; Start-Sleep 2
$kept = @(Get-ChildItem $private -Recurse -File -ErrorAction SilentlyContinue | Where-Object FullName -like '*Brother Pdfly*')
Check "its settings are in the package's own folder ($($kept.Count) files)" ($kept.Count -gt 0)
Check 'and not in the folder an installed copy uses' ($hadSettings -or -not (Test-Path $roaming))
Remove-AppxPackage $got.PackageFullName
Check 'Windows removes it' (-not (Get-AppxPackage $identity.Name))
Check 'and its settings and command go with it' (-not (Test-Path $private) -and -not (Test-Path $alias))
Check 'the PDF it made stays' (Test-Path $pdf)
Note "$($script:failed) checks failed"

# ---- Microsoft's own certification kit, where Windows has it. Its verdict is reported, and read by a person.
$kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
if (Test-Path $kit) {
  $xml = Join-Path $Out 'certification.xml'
  & $kit reset | Out-Null
  $run = Start-Process $kit -ArgumentList 'test', '-appxpackagepath', "`"$signed`"", '-reportoutputpath', "`"$xml`"" -PassThru -NoNewWindow
  if (-not $run.WaitForExit(1200000)) { $run.Kill(); Note 'certification kit: stopped after 20 minutes' }
  if (Test-Path $xml) {
    [xml] $r = Get-Content $xml -Raw
    Note "certification kit: overall $($r.REPORT.OVERALL_RESULT)"
    foreach ($t in $r.SelectNodes('//TEST')) {
      $result = "$($t.RESULT.InnerText)".Trim(); if ($result -ne 'PASS') { Note "  $result  $($t.NAME) $(($t.MESSAGES.MESSAGE | ForEach-Object TEXT) -join ' | ')" }
    }
  } else { Note 'certification kit: no report' }
} else { Note 'certification kit: not on this Windows' }
exit [int]($script:failed -gt 0)
