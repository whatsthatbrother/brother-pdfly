# Two things only a real Windows shows (upstream reports #5001 and #5879):
#   1. a PDF saved into a folder of a network share is there, and neither it nor the folder ends up hidden;
#   2. the MSI run by the system account, as management tools run it, refuses with a reason unless it is told
#      to install for everyone, and then does install for everyone.
#
#   pwsh packaging/windows/check-share-and-system.ps1 -Portable <portable.zip> -Msi <brother-pdfly.msi>
#
# Meant for a throwaway Windows: it shares a folder, adds a scheduled task and installs the app.
param([Parameter(Mandatory)] [string] $Portable, [Parameter(Mandatory)] [string] $Msi)
$ErrorActionPreference = 'Stop'
$failed = 0
function Check([string] $what, [bool] $ok) {
  Write-Output "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what"
  if (-not $ok) { $script:failed++ }
}

# ---- 1. a network share
$dir = Join-Path $env:SystemDrive 'share-check'
$app = Join-Path $dir 'app'; $shared = Join-Path $dir 'shared'
New-Item -ItemType Directory $app, (Join-Path $shared 'Invoices') | Out-Null
Expand-Archive $Portable $app -Force
$cli = (Get-ChildItem $app -Recurse -Filter 'brother-pdfly-cli.exe' | Select-Object -First 1).FullName
New-SmbShare -Name 'PdflyCheck' -Path $shared -FullAccess $env:USERNAME | Out-Null
$folder = "\\$env:COMPUTERNAME\PdflyCheck\Invoices"
$before = (Get-Item $folder -Force).Attributes
$bad = [System.IO.FileAttributes] 'Hidden, System, Temporary, Offline'
$script = Join-Path $dir 'save.json'
foreach ($round in 'a new file', 'a file that is there already') {
  $steps = @(
    @{ tool = 'doc_create'; args = @{ from = 'text'; text = "Saved to a share: $round" } },
    @{ tool = 'doc_save'; args = @{ doc = 1; path = 'saved.pdf' } }
  )
  ConvertTo-Json $steps -Depth 5 | Set-Content $script
  & $cli run --script $script --root $folder 2>&1 | Out-String | Write-Output
  Check "saving $round to $folder" ($LASTEXITCODE -eq 0)
  # Without -Force: what a person sees in the folder.
  $seen = @(Get-ChildItem $folder)
  Check "the folder shows the file and nothing else ($($seen.Name -join ', '))" ($seen.Count -eq 1 -and $seen[0].Name -eq 'saved.pdf' -and $seen[0].Length -gt 0)
  Check "nothing hidden is left in the folder" (@(Get-ChildItem $folder -Force).Count -eq $seen.Count)
  $file = (Get-Item (Join-Path $folder 'saved.pdf') -Force).Attributes
  Check "the file is not hidden ($file)" (-not ($file -band $bad))
  $now = (Get-Item $folder -Force).Attributes
  Check "the folder is as it was ($before, now $now)" ($now -eq $before)
  Check "the share shows the folder" (@(Get-ChildItem (Split-Path $folder)).Name -contains 'Invoices')
}
Remove-SmbShare -Name 'PdflyCheck' -Force

# ---- 2. the system account
function Install-AsSystem([string] $arguments) {
  $action = New-ScheduledTaskAction -Execute 'msiexec.exe' -Argument $arguments
  $who = New-ScheduledTaskPrincipal -UserId 'NT AUTHORITY\SYSTEM' -LogonType ServiceAccount -RunLevel Highest
  Register-ScheduledTask -TaskName 'PdflyCheck' -Action $action -Principal $who -Force | Out-Null
  Start-ScheduledTask -TaskName 'PdflyCheck'
  do { Start-Sleep 2 } while ((Get-ScheduledTask -TaskName 'PdflyCheck').State -eq 'Running')
  $result = (Get-ScheduledTaskInfo -TaskName 'PdflyCheck').LastTaskResult
  Unregister-ScheduledTask -TaskName 'PdflyCheck' -Confirm:$false
  $result
}
function Installed { @(Get-ChildItem $env:ProgramFiles -Recurse -Depth 4 -Filter 'brother-pdfly.exe' -ErrorAction SilentlyContinue).Count -gt 0 }
$Msi = (Resolve-Path $Msi).Path
$log = Join-Path $dir 'plain.log'
$code = Install-AsSystem "/i `"$Msi`" /qn /norestart /l*v `"$log`""
Check "the system account is refused without ALLUSERS=1 (code $code)" ($code -eq 1603 -and -not (Installed))
Check 'the log says what to pass' ([bool](Select-String -Path $log -Pattern 'ALLUSERS=1' -SimpleMatch -Quiet))
$log = Join-Path $dir 'everyone.log'
$code = Install-AsSystem "/i `"$Msi`" ALLUSERS=1 /qn /norestart /l*v `"$log`""
Check "with ALLUSERS=1 it installs for everyone (code $code)" ($code -eq 0 -and (Installed))
$code = Install-AsSystem "/x `"$Msi`" /qn /norestart"
Check "and it is removed again (code $code)" ($code -eq 0 -and -not (Installed))

Write-Output "$failed checks failed"
if ($failed) { exit 1 }
