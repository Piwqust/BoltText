# Gives text files back to the programs that opened them before BoltText.
#
#   powershell -ExecutionPolicy Bypass -File restore.ps1 [-Remove]
#
# -Remove also takes BoltText itself away. Settings and drafts in %APPDATA%\BoltText stay: there may be unsaved texts.
#
# Programs that were chosen by hand in Windows were never touched. Where BoltText was chosen by hand meanwhile, that choice is
# taken back; the one before it is sealed by Windows and cannot be written again, so these types are named at the end.
param(
    [switch]$Remove,
    # Another place for a rehearsal.
    [string]$Registry = 'HKCU:\Software',
    [string]$Programs = ([Environment]::GetFolderPath('Programs'))
)
$ErrorActionPreference = 'Stop'
$folder = $PSScriptRoot
$classes = "$Registry\Classes"
$choices = "$Registry\Microsoft\Windows\CurrentVersion\Explorer\FileExts"
$saved = Join-Path $folder 'backup\associations.json'
if (-not (Test-Path -LiteralPath $saved)) { throw "There is no $saved" }
# Windows lets nobody write a choice, but it may be deleted. Remove-Item asks for the right to write as well and is refused.
function Remove-Choice([string]$type) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$choices\$type".Substring(6), $true)
    try { $key.DeleteSubKey('UserChoice', $false) } finally { $key.Close() }
}
$again = @()
foreach ($was in (Get-Content -LiteralPath $saved -Raw -Encoding UTF8 | ConvertFrom-Json)) {
    $key = "$classes\$($was.type)"
    $with = "$key\OpenWithProgids"
    if (Test-Path -LiteralPath $with) {
        foreach ($name in (Get-Item -LiteralPath $with).Property | Where-Object { $_ -like 'BoltText.*' }) {
            Remove-ItemProperty -LiteralPath $with -Name $name
        }
    }
    $choice = "$choices\$($was.type)\UserChoice"
    $now = if (Test-Path -LiteralPath $choice) { (Get-Item -LiteralPath $choice).GetValue('ProgId') } else { $null }
    if ("$now" -match '^(BoltText\.|Applications\\BoltText)') {
        try { Remove-Choice $was.type } catch { Write-Output "Windows keeps BoltText for $($was.type)" }
        $now = $null
        if ($was.choice) { $again += "$($was.type) ($($was.choice))" }
    }
    # The next best thing to a choice that is gone.
    $program = if ($was.choice -and $now -ne $was.choice) { $was.choice } else { $was.class }
    if ($program) {
        if (-not (Test-Path -LiteralPath $key)) { New-Item -Path $key -Force | Out-Null }
        Set-Item -LiteralPath $key -Value $program
    } elseif (Test-Path -LiteralPath $key) {
        # Empty is not the same as none: none lets the program of the whole computer through.
        $open = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($key.Substring(6), $true)
        $open.DeleteValue('', $false)
        $open.Close()
        if (-not $was.had_key) {
            # Made for BoltText; it goes unless somebody else has written into it since.
            foreach ($made in $with, $key) {
                $empty = (Test-Path -LiteralPath $made) -and -not (Get-Item -LiteralPath $made).ValueCount -and -not (Get-Item -LiteralPath $made).SubKeyCount
                if ($empty) { Remove-Item -LiteralPath $made -Force }
            }
        }
    }
}
Write-Output 'Text files open as they did before.'
if ($again) {
    Write-Output "Choose these again in Windows, it does not let a program do that: $($again -join ', ')"
}
if ($Remove) {
    $exe = Join-Path $folder 'BoltText.exe'
    if (Test-Path -LiteralPath $exe) { & $exe --quit | Out-Null; Start-Sleep -Milliseconds 1500 }
    $keys = @(Get-ChildItem -LiteralPath $classes | Where-Object { $_.PSChildName -like 'BoltText.*' } | ForEach-Object { "$classes\$($_.PSChildName)" })
    $keys += "$classes\Applications\BoltText.exe"
    $keys += "$Registry\BoltText", "$Registry\Microsoft\Windows\CurrentVersion\App Paths\BoltText.exe", "$Registry\Microsoft\Windows\CurrentVersion\Uninstall\BoltText"
    $keys | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Remove-Item -LiteralPath $_ -Recurse -Force }
    Remove-ItemProperty "$Registry\RegisteredApplications" -Name BoltText -ErrorAction SilentlyContinue
    Remove-ItemProperty "$Registry\Microsoft\Windows\CurrentVersion\Run" -Name BoltText -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Programs 'BoltText.lnk') -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $exe -ErrorAction SilentlyContinue
    Write-Output "BoltText is gone. The backup is still in $folder\backup"
}
Add-Type -Namespace BoltText -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);'
[BoltText.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
