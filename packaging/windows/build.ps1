# Letterpin for Windows as people get it: letterpin-setup.exe and letterpin-windows-x64.zip, in dist\windows.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\build.ps1
#
#   -Local         quicker to build, larger (the profile "local")
#   -Arch arm64    for 64-bit ARM: letterpin-windows-arm64.zip and letterpin-setup-arm64.exe
#   -NoBuild       packs the program that is already built
#   -NoSetup       only the zip: nothing but Rust is needed for it
#   -Out <folder>
#
# The installer is made by Inno Setup 6.7 or later (https://jrsoftware.org/isdl.php). It is looked for in $env:ISCC, on the
# PATH and where it installs itself.
#
# With $env:SIGN_CERTIFICATE (the path of a .pfx) and $env:SIGN_PASSWORD the program, the installer and the uninstaller are
# signed with signtool, see docs\RELEASING.md.
param(
    [ValidateSet('x64', 'arm64')][string]$Arch = 'x64',
    [switch]$Local,
    [switch]$NoBuild,
    [switch]$NoSetup,
    [string]$Out
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Out) { $Out = Join-Path $root 'dist\windows' }
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path -LiteralPath $Out).Path
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$triple = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }[$Arch]
$suits = if ($Local) { 'local' } else { 'release' }
$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$notices = Join-Path $root 'THIRD-PARTY-NOTICES.md'
if (-not (Test-Path -LiteralPath $notices)) { throw 'THIRD-PARTY-NOTICES.md is missing: tools\third_party.py writes it' }

# Starts a program and stops if it fails: PowerShell itself would go on.
function Invoke-Tool([string]$what, [string[]]$words) {
    & $what @words
    if ($LASTEXITCODE) { throw "$what ended with $LASTEXITCODE" }
}

# ---- the program
Push-Location $root
try {
    if (-not $NoBuild) {
        Invoke-Tool cargo @('build', '--locked', '--profile', $suits, '--target', $triple, '-p', 'letterpin')
    }
    $icons = Join-Path $target 'icons'
    if (-not $NoSetup) { Invoke-Tool cargo @('run', '--locked', '--release', '-p', 'letterpin-icons', '--', $icons) }
} finally { Pop-Location }
$work = Join-Path $target "package-$Arch"
if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
$inside = Join-Path $work 'Letterpin'
New-Item -ItemType Directory -Force -Path $inside | Out-Null
$exe = Join-Path $inside 'letterpin.exe'
Copy-Item -LiteralPath (Join-Path $target "$triple\$suits\letterpin.exe") -Destination $exe
$has = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
if ($has -notlike "$version*") { throw "The program is of version $has, and Cargo.toml says $version" }

# ---- the signature
$sign = $null
if ($env:SIGN_CERTIFICATE) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $signtool = Get-ChildItem -Path "$kits\*\x64\signtool.exe" | Sort-Object FullName | Select-Object -Last 1 -ExpandProperty FullName
    if (-not $signtool) { throw 'signtool.exe is missing: it comes with the Windows SDK' }
    $sign = @('sign', '/f', $env:SIGN_CERTIFICATE, '/p', $env:SIGN_PASSWORD, '/fd', 'SHA256', '/tr', 'http://timestamp.digicert.com', '/td', 'SHA256')
    # The words hold the password: a failure must not repeat them.
    & $signtool @sign $exe | Out-Null
    if ($LASTEXITCODE) { throw 'The program could not be signed' }
}

# ---- the zip
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $inside 'LICENSE.txt')
Copy-Item -LiteralPath $notices -Destination $inside
$zip = Join-Path $Out "letterpin-windows-$Arch.zip"
Remove-Item -LiteralPath $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $inside -DestinationPath $zip -CompressionLevel Optimal
Write-Output "$zip  $([math]::Round((Get-Item -LiteralPath $zip).Length / 1MB, 1)) MB"
if ($NoSetup) { return }

# ---- the installer
$places = @($env:ISCC, (Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source))
$places += foreach ($base in ${env:ProgramFiles(x86)}, $env:ProgramFiles, (Join-Path $env:LOCALAPPDATA 'Programs')) { Join-Path $base 'Inno Setup 6\ISCC.exe' }
$iscc = $places | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing: https://jrsoftware.org/isdl.php. Or give -NoSetup' }
$name = if ($Arch -eq 'x64') { 'letterpin-setup' } else { "letterpin-setup-$Arch" }
$suited = if ($Arch -eq 'x64') { 'x64compatible' } else { 'arm64' }
$words = @('/Q', "/DVersion=$version", "/DExe=$exe", "/DIcon=$(Join-Path $icons 'letterpin.ico')", "/DNotices=$notices", "/DArch=$suited", "/DName=$name", "/O$Out")
if ($sign) {
    # Inno Setup wants its quotes as $q and puts the file in place of $f.
    $quoted = ($sign | ForEach-Object { if ($_ -match '[\s\\]') { "`$q$_`$q" } else { $_ } }) -join ' '
    $words += '/DSign', "/Ssign=`$q$signtool`$q $quoted `$f"
}
$words += Join-Path $PSScriptRoot 'setup.iss'
& $iscc @words
if ($LASTEXITCODE) { throw 'Inno Setup could not make the installer' }
$setup = Join-Path $Out "$name.exe"
Write-Output "$setup  $([math]::Round((Get-Item -LiteralPath $setup).Length / 1MB, 1)) MB"
