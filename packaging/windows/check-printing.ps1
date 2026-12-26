# Prints a page with the command-line program of a portable Brother Pdfly to a "Microsoft Print to PDF" queue whose
# port is a file, and checks that the file came out and that a print helper, not the program itself, held the driver.
#
#   pwsh packaging/windows/check-printing.ps1 -Portable <portable.zip>
#
# Meant for a throwaway Windows: it adds a printer.
param([string] $Portable, [string] $Cli) # -Cli: the command-line program itself, in place of a portable zip
$ErrorActionPreference = 'Stop'
$dir = Join-Path ([System.IO.Path]::GetTempPath()) 'print-check'
if ($Cli) { New-Item -ItemType Directory -Force $dir | Out-Null; $program = Get-Item $Cli } else {
  Expand-Archive $Portable $dir -Force
  $program = Get-ChildItem $dir -Recurse -Filter 'brother-pdfly-cli.exe' | Select-Object -First 1
}
$out = Join-Path $dir 'printed.pdf'
$driver = 'Microsoft Print To PDF'
if (-not (Get-PrinterDriver -Name $driver -ErrorAction SilentlyContinue)) { Add-PrinterDriver -Name $driver }
Add-PrinterPort -Name $out
Add-Printer -Name 'Check' -DriverName $driver -PortName $out
$objects = '<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
  '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>',
  "<< /Length 47 >>`nstream`nBT /F1 24 Tf 72 700 Td (Printed by Pdfly) Tj ET`nendstream"
$pdf = "%PDF-1.7`n"; $at = @()
foreach ($o in $objects) { $at += $pdf.Length; $pdf += "$($at.Count) 0 obj`n$o`nendobj`n" }
$xref = $pdf.Length; $pdf += "xref`n0 5`n0000000000 65535 f `n"
foreach ($a in $at) { $pdf += "{0:D10} 00000 n `n" -f $a }
$pdf += "trailer`n<< /Size 5 /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n"
[System.IO.File]::WriteAllText((Join-Path $dir 'page.pdf'), $pdf)
$step = @(
  @{ tool = 'doc_open'; args = @{ path = 'page.pdf' } },
  @{ tool = 'doc_print'; args = @{ doc = 1; printer = 'Check' } }
)
$script = Join-Path $dir 'print.json'
ConvertTo-Json $step -Depth 5 | Set-Content $script
$log = Join-Path $dir 'log.txt'
$run = Start-Process $program.FullName -ArgumentList 'run', '--script', "`"$script`"", '--root', "`"$dir`"" -RedirectStandardOutput $log -RedirectStandardError "$log.err" -PassThru
$helper = $false
while (-not $run.HasExited) {
  if (Get-CimInstance Win32_Process -Filter "Name = '$($program.Name)'" | Where-Object CommandLine -like '*--craft-print-helper*') { $helper = $true }
  Start-Sleep -Milliseconds 100
}
Get-Content $log, "$log.err" | Select-Object -First 40 | Write-Output
for ($i = 0; $i -lt 30 -and -not ((Test-Path $out) -and (Get-Item $out).Length); $i++) { Start-Sleep 1 }
$size = if (Test-Path $out) { (Get-Item $out).Length } else { 0 }
Write-Output "PRINT helper seen: $helper; file: $size bytes"
if (-not $helper -or -not $size) { throw 'printing did not work' }
