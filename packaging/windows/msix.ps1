# Makes the Microsoft Store package (MSIX) out of a finished portable zip, so the Store gets the very programs the
# release has.
#
#   pwsh packaging/windows/msix.ps1 -Portable <brother-pdfly-…-portable.zip> -Out <folder>
#
# Out gets brother-pdfly-<version>-store-<arch>.msix, unsigned: the Store signs it. It is ready to upload only when
# store/identity.json holds what Partner Center gave ("reserved": true); before that the name says "test".
# Needs the Windows SDK (makeappx.exe, makepri.exe).
param(
  [Parameter(Mandatory)] [string] $Portable,
  [Parameter(Mandatory)] [string] $Out,
  [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$id = Get-Content (Join-Path $PSScriptRoot 'store\identity.json') -Raw | ConvertFrom-Json

function Sdk([string] $tool) {
  $found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\$tool" -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
  if (-not $found) { throw "$tool not found: install the Windows SDK" }
  $found.FullName
}
function Run([string] $tool, [string[]] $arguments) {
  $said = & (Sdk $tool) @arguments 2>&1 | Out-String
  if ($LASTEXITCODE -ne 0) { throw "$tool failed ($LASTEXITCODE):`n$said" }
}

$line = Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(\d+)\.(\d+)\.(\d+)' | Select-Object -First 1
$major, $minor, $patch = $line.Matches[0].Groups[1..3].Value
$version = "$major.$minor.$patch"
if ((Split-Path -Leaf $Portable) -notlike "*-$version-*") { throw "$(Split-Path -Leaf $Portable) is not version $version" }
# The Store takes no version that starts with 0 and keeps the fourth number for itself, so the first number is one
# more than ours: 0.24.1 is 1.24.1.0 there and 1.0.0 will be 2.0.0.0, always in the same order.
$storeVersion = "$([int]$major + 1).$minor.$patch.0"

$work = Join-Path ([System.IO.Path]::GetTempPath()) "pdfly-msix-$([guid]::NewGuid())"
$unzipped = Join-Path $work 'zip'; $stage = Join-Path $work 'package'; $assets = Join-Path $stage 'Assets'
New-Item -ItemType Directory -Force $unzipped, $assets, $Out | Out-Null
Expand-Archive $Portable $unzipped -Force
$from = (Get-ChildItem $unzipped -Recurse -Filter 'brother-pdfly.exe' | Select-Object -First 1).DirectoryName
Copy-Item (Join-Path $from '*') $stage -Recurse -Force
# It would keep the settings beside the program, where a Store package can't write.
Remove-Item (Join-Path $stage 'portable.txt')

# ---- pictures: each size drawn from the 1024-pixel icon, so none is kept in the repository
$icon = [System.Drawing.Image]::FromFile((Join-Path $root 'assets\app-icon\pdfcraft-1024.png'))
function Picture([string] $name, [int] $width, [int] $height, [double] $share, $source = $icon) {
  $bitmap = [System.Drawing.Bitmap]::new($width, $height); $g = [System.Drawing.Graphics]::FromImage($bitmap)
  $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingQuality = 'HighQuality'
  $side = [math]::Round([math]::Min($width, $height) * $share)
  $g.DrawImage($source, [System.Drawing.Rectangle]::new([int](($width - $side) / 2), [int](($height - $side) / 2), $side, $side))
  $g.Dispose(); $bitmap.Save((Join-Path $assets "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png); $bitmap.Dispose()
}
foreach ($scale in 100, 125, 150, 200, 400) {
  $of = { param($n) [int][math]::Round($n * $scale / 100) }
  Picture "StoreLogo.scale-$scale" (& $of 50) (& $of 50) 1
  Picture "Square44x44Logo.scale-$scale" (& $of 44) (& $of 44) 1
  Picture "Square150x150Logo.scale-$scale" (& $of 150) (& $of 150) 0.6
  Picture "Wide310x150Logo.scale-$scale" (& $of 310) (& $of 150) 0.6
}
# The taskbar and Explorer take these, without a plate behind them.
foreach ($size in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) {
  Picture "Square44x44Logo.targetsize-$size" $size $size 1
  Picture "Square44x44Logo.targetsize-${size}_altform-unplated" $size $size 1
  Picture "Square44x44Logo.targetsize-${size}_altform-lightunplated" $size $size 1
}
$document = [System.Drawing.Icon]::new((Join-Path $root 'assets\app-icon\pdfcraft-document.ico'), 256, 256).ToBitmap()
foreach ($size in 16, 24, 32, 48, 64, 256) { Picture "Document.targetsize-$size" $size $size 1 $document }
$icon.Dispose(); $document.Dispose()

# ---- the manifest
$text = Get-Content (Join-Path $PSScriptRoot 'store\AppxManifest.xml.in') -Raw
$values = @{ NAME = $id.name; PUBLISHER = $id.publisher; VERSION = $storeVersion; ARCH = $Arch; DISPLAY_NAME = $id.displayName; PUBLISHER_DISPLAY_NAME = $id.publisherDisplayName }
foreach ($key in $values.Keys) { $text = $text.Replace("@$key@", [System.Security.SecurityElement]::Escape($values[$key])) }
if ($text -match '@[A-Z_]+@') { throw "the manifest has no value for $($Matches[0])" }
[System.IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $text)

# ---- the index of pictures by size, and the package
$config = Join-Path $work 'priconfig.xml'
Run 'makepri.exe' 'createconfig', '/cf', $config, '/dq', 'en-US', '/pv', '10.0.0', '/o'
# One index with every size in it: without this makepri splits the sizes into packages of their own.
[xml] $x = Get-Content $config -Raw
$x.SelectNodes('//packaging') | ForEach-Object { [void]$_.ParentNode.RemoveChild($_) }
$x.Save($config)
Run 'makepri.exe' 'new', '/pr', $stage, '/cf', $config, '/of', (Join-Path $stage 'resources.pri'), '/mn', (Join-Path $stage 'AppxManifest.xml'), '/o'
$kind = if ($id.reserved) { 'store' } else { 'store-test' }
$package = Join-Path $Out "brother-pdfly-$version-$kind-$Arch.msix"
Run 'makeappx.exe' 'pack', '/d', $stage, '/p', $package, '/o'
Remove-Item $work -Recurse -Force
Write-Output "$package, version $storeVersion, $([math]::Round((Get-Item $package).Length / 1MB)) MB"
if (-not $id.reserved) { Write-Output 'A test package: store/identity.json still has stand-ins for the name and publisher.' }
