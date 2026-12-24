# Installs what letterpin-setup.exe brings, looks at it, and takes it away again: as a rehearsal, in a folder and a place of the
# registry of its own. A Letterpin that is installed on this computer is not touched, and no window appears.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\check.ps1 -Setup dist\windows\letterpin-setup.exe
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$Setup = (Resolve-Path -LiteralPath $Setup).Path
$place = "Software\LetterpinRehearsal$PID"
$key = "HKCU:\$place"
$work = Join-Path ([IO.Path]::GetTempPath()) "letterpin-rehearsal-$PID"
$folder = Join-Path $work 'Programs\Letterpin'
$menu = Join-Path $work 'Menu'
$classes = "$key\Classes"

function Get-Value([string]$path, [string]$name) {
    if (Test-Path -LiteralPath $path) { (Get-Item -LiteralPath $path).GetValue($name, $null, 'DoNotExpandEnvironmentNames') }
}
function Assert-Same($is, $want, [string]$what) {
    if ("$is" -ne "$want") { throw "$what is '$is' and not '$want'" }
}
function Invoke-Quiet([string]$program, [string[]]$more) {
    $words = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/REGISTRY=$place", "/PROGRAMS=`"$menu`"") + $more
    $run = Start-Process -FilePath $program -ArgumentList $words -PassThru -Wait -WindowStyle Hidden
    if ($run.ExitCode) { throw "$program ended with $($run.ExitCode). It wrote $work\log.txt" }
}
function Get-Everything {
    if (-not (Test-Path -LiteralPath $key)) { return '' }
    Get-ChildItem -LiteralPath $key -Recurse | ForEach-Object {
        $one = $_
        "$($one.Name) " + (($one.GetValueNames() | Sort-Object | ForEach-Object { "$_=$($one.GetValue($_, $null, 'DoNotExpandEnvironmentNames'))" }) -join '; ')
    } | Sort-Object | Out-String
}

New-Item -ItemType Directory -Force -Path $menu | Out-Null
try {
    # What is there before: a kind of file with a program, one with an empty key, and a path with a part that changes.
    New-Item -Path "$classes\.txt" -Force | Out-Null
    Set-Item -LiteralPath "$classes\.txt" -Value 'txtfile'
    New-Item -Path "$classes\.log\OpenWithProgids" -Force | Out-Null
    Set-ItemProperty -LiteralPath "$classes\.log\OpenWithProgids" -Name 'somebody.else' -Value ''
    New-Item -Path "$key\Environment" -Force | Out-Null
    New-ItemProperty -LiteralPath "$key\Environment" -Name Path -PropertyType ExpandString -Value '%USERPROFILE%\bin;C:\tools' | Out-Null
    foreach ($made in "$key\RegisteredApplications", "$key\Microsoft\Windows\CurrentVersion\App Paths", "$classes\Applications") { New-Item -Path $made -Force | Out-Null }
    $before = Get-Everything

    # Twice: the second is an update, and with other tasks.
    Invoke-Quiet $Setup @("/DIR=`"$folder`"", '/TASKS="texts,code,path"', "/LOG=`"$work\log.txt`"")
    Assert-Same (Get-Value "$classes\.rs" '') 'Letterpin.Code' 'The program for .rs'
    Invoke-Quiet $Setup @("/DIR=`"$folder`"", '/TASKS="texts,path"', "/LOG=`"$work\log.txt`"")
    $exe = Join-Path $folder 'Letterpin.exe'
    foreach ($file in $exe, (Join-Path $folder 'LICENSE.txt'), (Join-Path $folder 'THIRD-PARTY-NOTICES.md'), (Join-Path $menu 'Letterpin.lnk')) {
        if (-not (Test-Path -LiteralPath $file)) { throw "$file is missing" }
    }
    Assert-Same (Get-Value "$classes\.txt" '') 'Letterpin.Text' 'The program for .txt'
    Assert-Same (Get-Value "$classes\.md" '') 'Letterpin.Markdown' 'The program for .md'
    Assert-Same (Get-Value "$classes\.rs" '') '' 'The program for .rs, which is not wanted any more,'
    Assert-Same (Get-Value "$classes\Letterpin.Code\shell\open\command" '') "`"$exe`" `"%1`"" 'The command'
    Assert-Same (Get-Value "$key\Letterpin\Capabilities\FileAssociations" '.rs') 'Letterpin.Code' 'What Windows is told about .rs'
    Assert-Same (Get-Value "$key\Environment" 'Path') "%USERPROFILE%\bin;C:\tools;$folder" 'The path'
    $said = & $exe --version | Out-String
    if ($said -notmatch 'Letterpin \d+\.\d+\.\d+') { throw "It says: $said" }

    # Somebody has chosen another program for one of them since.
    Set-Item -LiteralPath "$classes\.md" -Value 'another.editor'
    Invoke-Quiet (Join-Path $folder 'unins000.exe') @()
    # The uninstaller goes on from a copy of itself for a moment.
    for ($n = 0; $n -lt 100 -and (Test-Path -LiteralPath $exe); $n++) { Start-Sleep -Milliseconds 100 }
    if (Test-Path -LiteralPath $exe) { throw 'The program is still there' }
    if (Test-Path -LiteralPath (Join-Path $menu 'Letterpin.lnk')) { throw 'The shortcut is still there' }
    Assert-Same (Get-Value "$classes\.md" '') 'another.editor' 'The program for .md that somebody has chosen'
    Remove-Item -LiteralPath "$classes\.md" -Recurse
    Assert-Same (Get-Everything) $before 'The registry afterwards'
    Write-Output 'It installs, updates and goes, and everything is as it was.'
} finally {
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
