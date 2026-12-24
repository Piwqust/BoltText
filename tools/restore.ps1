# Gives text files back to the programs that opened them before Folio.
#
#   powershell -ExecutionPolicy Bypass -File restore.ps1 [-Remove]
#
# -Remove also takes Folio itself away. Settings and drafts in %APPDATA%\Folio stay: there may be unsaved texts.
#
# A program that was chosen by hand in Windows cannot be put back as such: Windows seals these choices. The type gets the
# same program as its ordinary one instead, which opens files just the same.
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
$left = @()
foreach ($was in (Get-Content -LiteralPath $saved -Raw -Encoding UTF8 | ConvertFrom-Json)) {
    $key = "$classes\$($was.type)"
    $with = "$key\OpenWithProgids"
    if (Test-Path -LiteralPath $with) {
        foreach ($name in (Get-Item -LiteralPath $with).Property | Where-Object { $_ -like 'Folio.*' }) {
            Remove-ItemProperty -LiteralPath $with -Name $name
        }
    }
    # Folio may have been chosen by hand meanwhile.
    $choice = "$choices\$($was.type)\UserChoice"
    if ((Test-Path -LiteralPath $choice) -and "$((Get-Item -LiteralPath $choice).GetValue('ProgId'))" -match '^(Folio\.|Applications\\Folio)') {
        try { Remove-Item -LiteralPath $choice -Force -ErrorAction Stop } catch { $left += $was.type }
    }
    $program = if ($was.choice) { $was.choice } else { $was.class }
    if ($program) {
        if (-not (Test-Path -LiteralPath $key)) { New-Item -Path $key -Force | Out-Null }
        Set-Item -LiteralPath $key -Value $program
    } elseif (Test-Path -LiteralPath $key) {
        if ($was.had_key) {
            # Empty is not the same as none: none lets the program of the whole computer through.
            $open = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($key.Substring(6), $true)
            $open.DeleteValue('', $false)
            $open.Close()
        } else {
            Remove-Item -LiteralPath $key -Recurse -Force
        }
    }
}
Write-Output 'Text files open as they did before.'
if ($left) { Write-Output "Windows keeps Folio for: $($left -join ' ')" }
if ($Remove) {
    $exe = Join-Path $folder 'Folio.exe'
    if (Test-Path -LiteralPath $exe) { & $exe --quit | Out-Null; Start-Sleep -Milliseconds 1500 }
    $keys = @('Folio.Markdown', 'Folio.Text', 'Folio.Data', 'Folio.Code', 'Applications\Folio.exe') | ForEach-Object { "$classes\$_" }
    $keys += "$Registry\Folio", "$Registry\Microsoft\Windows\CurrentVersion\App Paths\Folio.exe", "$Registry\Microsoft\Windows\CurrentVersion\Uninstall\Folio"
    $keys | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Remove-Item -LiteralPath $_ -Recurse -Force }
    Remove-ItemProperty "$Registry\RegisteredApplications" -Name Folio -ErrorAction SilentlyContinue
    Remove-ItemProperty "$Registry\Microsoft\Windows\CurrentVersion\Run" -Name Folio -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Programs 'Folio.lnk') -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $exe -ErrorAction SilentlyContinue
    Write-Output "Folio is gone. The backup is still in $folder\backup"
}
Add-Type -Namespace Folio -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);'
[Folio.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
