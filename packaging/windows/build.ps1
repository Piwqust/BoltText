# BoltText for Windows as people get it: bolttext-setup.exe and bolttext-windows-x64.zip, in dist\windows.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\build.ps1
#
#   -Local         quicker to build, larger (the profile "local")
#   -Arch arm64    for 64-bit ARM: bolttext-windows-arm64.zip and bolttext-setup-arm64.exe
#   -NoBuild       packs the program that is already built. The installer is always built
#   -NoSetup       only the zip
#   -Out <folder>
#
# Nothing but Rust is needed. The installer is a program of its own, crates\setup, and bolttext-pack puts the files of BoltText
# behind its end.
#
# With $env:SIGN_CERTIFICATE (the path of a .pfx) and $env:SIGN_PASSWORD the program and the installer are signed with
# signtool, see docs\RELEASING.md.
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

# ---- the signature
$signtool = $null
if ($env:SIGN_CERTIFICATE) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $signtool = Get-ChildItem -Path "$kits\*\x64\signtool.exe" | Sort-Object FullName | Select-Object -Last 1 -ExpandProperty FullName
    if (-not $signtool) { throw 'signtool.exe is missing: it comes with the Windows SDK' }
}
function Add-Signature([string]$file) {
    if (-not $signtool) { return }
    # The words hold the password: a failure must not repeat them.
    & $signtool sign /f $env:SIGN_CERTIFICATE /p $env:SIGN_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $file | Out-Null
    if ($LASTEXITCODE) { throw "$(Split-Path -Leaf $file) could not be signed" }
}

# ---- the program
Push-Location $root
try {
    if (-not $NoBuild) { Invoke-Tool cargo @('build', '--locked', '--profile', $suits, '--target', $triple, '-p', 'bolttext') }
} finally { Pop-Location }
$work = Join-Path $target "package-$Arch"
if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
$inside = Join-Path $work 'BoltText'
New-Item -ItemType Directory -Force -Path $inside | Out-Null
$exe = Join-Path $inside 'bolttext.exe'
Copy-Item -LiteralPath (Join-Path $target "$triple\$suits\bolttext.exe") -Destination $exe
$has = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
if ($has -notlike "$version*") { throw "The program is of version $has, and Cargo.toml says $version" }
Add-Signature $exe

# ---- the zip
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $inside 'LICENSE.txt')
Copy-Item -LiteralPath $notices -Destination $inside
$zip = Join-Path $Out "bolttext-windows-$Arch.zip"
Remove-Item -LiteralPath $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $inside -DestinationPath $zip -CompressionLevel Optimal
Write-Output "$zip  $([math]::Round((Get-Item -LiteralPath $zip).Length / 1MB, 1)) MB"
if ($NoSetup) { return }

# ---- the installer
$suitsSetup = if ($Local) { 'local' } else { 'setup' }
$own = ((& rustc -vV) -match '^host: ') -replace '^host: ', ''
$setup = @('build', '--locked', '--profile', $suitsSetup, '-p', 'bolttext-setup')
Push-Location $root
try {
    if ("$own" -eq $triple) {
        Invoke-Tool cargo ($setup + @('--bins', '--target', $triple))
    } else {
        # The installer is for another computer, and what packs it runs on this one.
        Invoke-Tool cargo ($setup + @('--bin', 'bolttext-setup', '--target', $triple))
        Invoke-Tool cargo ($setup + @('--bin', 'bolttext-pack', '--target', "$own"))
    }
} finally { Pop-Location }
# As the files will be called.
$files = Join-Path $work 'files'
New-Item -ItemType Directory -Force -Path $files | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $files 'BoltText.exe')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'types.txt') -Destination $files
Copy-Item -LiteralPath (Join-Path $inside 'LICENSE.txt') -Destination $files
Copy-Item -LiteralPath $notices -Destination $files
$name = if ($Arch -eq 'x64') { 'bolttext-setup.exe' } else { "bolttext-setup-$Arch.exe" }
$made = Join-Path $Out $name
$level = if ($Local) { '3' } else { '19' }
$words = @('--setup', (Join-Path $target "$triple\$suitsSetup\bolttext-setup.exe"), '--out', $made, '--version', $version, '--level', $level)
$words += 'BoltText.exe', 'types.txt', 'LICENSE.txt', 'THIRD-PARTY-NOTICES.md' | ForEach-Object { Join-Path $files $_ }
Invoke-Tool (Join-Path $target "$own\$suitsSetup\bolttext-pack.exe") $words
Add-Signature $made
