param([string] $role, [string] $dir)
$log = "C:\probe\$role.txt"
$listeners = @()
foreach ($p in "$env:LOCALAPPDATA\Brother Pdfly\p.sock", "$env:TEMP\p.sock", "$env:LOCALAPPDATA\Packages\$dir\LocalState\p.sock", "$env:LOCALAPPDATA\Packages\$dir\AC\p.sock", "$env:LOCALAPPDATA\Packages\$dir\p.sock", "$env:USERPROFILE\p.sock", "$env:LOCALAPPDATA\Temp\p2.sock") {
  try {
    $s = [System.Net.Sockets.Socket]::new('Unix', 'Stream', 'Unspecified'); $e = [System.Net.Sockets.UnixDomainSocketEndPoint]::new($p)
    if ($role -eq 'listen') { New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null; $s.Bind($e); $s.Listen(4); $listeners += $s } else { $s.Connect($e) }
    Add-Content $log "ok $role $($p.Length) $p"
  } catch { Add-Content $log "NO $role $($p.Length) $p : $($_.Exception.InnerException.Message) $($_.Exception.Message)" }
}
if ($role -eq 'listen') { Start-Sleep 40 }
