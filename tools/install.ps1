# Puts BoltText into place for the person who runs this, and makes it the program for text files.
#
#   powershell -ExecutionPolicy Bypass -File install.ps1 [-Exe <BoltText.exe>] [-NoDefaults]
#
# Before anything is changed, everything it touches is written down in <install folder>\backup; restore.ps1 beside it puts
# that back. Nothing here needs an administrator, and nothing outside HKEY_CURRENT_USER is changed.
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\dist\BoltText.exe'),
    [string]$Folder = (Join-Path $env:LOCALAPPDATA 'Programs\BoltText'),
    [switch]$NoDefaults,
    # Another place for a rehearsal.
    [string]$Registry = 'HKCU:\Software',
    [string]$Programs = ([Environment]::GetFolderPath('Programs'))
)
$ErrorActionPreference = 'Stop'

# One list for this script and for the installer. Every ending is a kind of its own, for the sake of its icon; the whole kinds are
# those Windows was told about until 0.4, and it still asks for them where BoltText was chosen by hand.
$kinds = [ordered]@{}; $types = [ordered]@{}
foreach ($line in Get-Content -LiteralPath (Join-Path $PSScriptRoot '..\packaging\windows\types.txt') | Where-Object { $_ -and $_ -notlike '#*' }) {
    $whole, $title, $endings = $line.Split('|')
    $name, $icon = $whole.Split(':')
    $kinds["BoltText.$name"] = @{ Title = $title; Icon = $icon }
    foreach ($word in $endings.Split(' ')) {
        $type, $icon = $word.Split(':')
        $kinds["BoltText$type"] = @{ Title = $title; Icon = $icon }
        $types[$type] = "BoltText$type"
    }
}
$classes = "$Registry\Classes"
$choices = "$Registry\Microsoft\Windows\CurrentVersion\Explorer\FileExts"
$installed = Join-Path $Folder 'BoltText.exe'
$backup = Join-Path $Folder 'backup'

function Read-Default([string]$key) {
    if (Test-Path -LiteralPath $key) { (Get-Item -LiteralPath $key).GetValue('') } else { $null }
}
function Set-Default([string]$key, [string]$value) {
    if (-not (Test-Path -LiteralPath $key)) { New-Item -Path $key -Force | Out-Null }
    Set-Item -LiteralPath $key -Value $value
}

# ---- the same program under its old name
# It goes first and by its own means, which put everything back as it was before it. So what is written down below is what
# opened these files before either of the two. Its settings and drafts stay, and BoltText takes them over when it starts.
$old = Join-Path (Split-Path -Parent $Folder) 'Folio'
if ((Test-Path -LiteralPath (Join-Path $old 'Folio.exe')) -and (Test-Path -LiteralPath (Join-Path $old 'backup\associations.json'))) {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $old 'restore.ps1') -Remove -Registry $Registry -Programs $Programs
    if ($LASTEXITCODE) { throw "Folio in $old could not be removed, and nothing was changed after that" }
}

# ---- what is there now
New-Item -ItemType Directory -Force -Path $backup | Out-Null
$saved = Join-Path $backup 'associations.json'
if (-not (Test-Path -LiteralPath $saved)) {
    $before = foreach ($type in $types.Keys) {
        $class = "$classes\$type"
        [pscustomobject]@{
            type    = $type
            choice  = if (Test-Path -LiteralPath "$choices\$type\UserChoice") { (Get-Item -LiteralPath "$choices\$type\UserChoice").GetValue('ProgId') } else { $null }
            had_key = Test-Path -LiteralPath $class
            class   = Read-Default $class
        }
    }
    $before | ConvertTo-Json | Set-Content -LiteralPath $saved -Encoding UTF8
    # The same as Windows writes it, should somebody want to look.
    & reg.exe export 'HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts' (Join-Path $backup 'FileExts.reg') /y | Out-Null
    & reg.exe export 'HKCU\Software\Classes' (Join-Path $backup 'Classes.reg') /y | Out-Null
    Write-Output "Written down: $(@($before).Count) types in $backup"
}

# ---- the program
if (Test-Path -LiteralPath $installed) {
    & $installed --quit | Out-Null
    Start-Sleep -Milliseconds 1500
}
Copy-Item -LiteralPath $Exe -Destination $installed -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'restore.ps1') -Destination $Folder -Force
$version = (Get-Item -LiteralPath $installed).VersionInfo.ProductVersion

$command = "`"$installed`" `"%1`""
foreach ($id in $kinds.Keys) {
    Set-Default "$classes\$id" $kinds[$id].Title
    Set-Default "$classes\$id\DefaultIcon" "$installed,-$($kinds[$id].Icon)"
    Set-Default "$classes\$id\shell\open\command" $command
}
$app = "$classes\Applications\BoltText.exe"
Set-Default "$app\shell\open\command" $command
Set-ItemProperty -LiteralPath $app -Name FriendlyAppName -Value 'BoltText'
New-Item -Path "$app\SupportedTypes" -Force | Out-Null
$abilities = "$Registry\BoltText\Capabilities"
New-Item -Path "$abilities\FileAssociations" -Force | Out-Null
Set-ItemProperty -LiteralPath $abilities -Name ApplicationName -Value 'BoltText'
Set-ItemProperty -LiteralPath $abilities -Name ApplicationDescription -Value 'An editor for Markdown and any other text'
Set-ItemProperty -LiteralPath $abilities -Name ApplicationIcon -Value "$installed,0"
foreach ($type in $types.Keys) {
    Set-ItemProperty -LiteralPath "$app\SupportedTypes" -Name $type -Value ''
    Set-ItemProperty -LiteralPath "$abilities\FileAssociations" -Name $type -Value $types[$type]
}
if (-not (Test-Path "$Registry\RegisteredApplications")) { New-Item "$Registry\RegisteredApplications" | Out-Null }
Set-ItemProperty "$Registry\RegisteredApplications" -Name BoltText -Value 'Software\BoltText\Capabilities'
Set-Default "$Registry\Microsoft\Windows\CurrentVersion\App Paths\BoltText.exe" $installed

$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $Programs 'BoltText.lnk'))
$link.TargetPath = $installed
$link.Description = 'BoltText'
$link.Save()

$entry = "$Registry\Microsoft\Windows\CurrentVersion\Uninstall\BoltText"
New-Item -Path $entry -Force | Out-Null
$remove = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $Folder 'restore.ps1')`" -Remove"
@{ DisplayName = 'BoltText'; DisplayVersion = "$version"; Publisher = 'BoltText'; DisplayIcon = $installed; InstallLocation = $Folder; UninstallString = $remove }.GetEnumerator() |
    ForEach-Object { Set-ItemProperty -LiteralPath $entry -Name $_.Key -Value $_.Value }
Set-ItemProperty -LiteralPath $entry -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -LiteralPath $entry -Name NoRepair -Value 1 -Type DWord

# ---- the default for text
if (-not $NoDefaults) {
    foreach ($type in $types.Keys) {
        Set-Default "$classes\$type" $types[$type]
        $with = "$classes\$type\OpenWithProgids"
        if (-not (Test-Path -LiteralPath $with)) { New-Item -Path $with -Force | Out-Null }
        # BoltText stands there once, not under its older names as well.
        foreach ($name in (Get-Item -LiteralPath $with).Property | Where-Object { $_ -like 'BoltText.*' }) { Remove-ItemProperty -LiteralPath $with -Name $name }
        Set-ItemProperty -LiteralPath $with -Name $types[$type] -Value ''
    }
}
Add-Type -Namespace BoltText -Name Shell -MemberDefinition @'
[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);
[DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
public static extern int AssocQueryString(int flags, int what, string type, string verb, System.Text.StringBuilder text, ref uint size);
'@
[BoltText.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Write-Output "BoltText is in $installed"
if ($NoDefaults) { return }

# A program chosen by hand stands above all this, and where several programs know a type, Windows wants the person to
# choose. Neither is touched: such a choice is sealed, and once deleted it could not be put back.
$ours = @(); $ask = @()
foreach ($type in $types.Keys) {
    $size = [uint32]1024
    $text = New-Object System.Text.StringBuilder 1024
    $answer = [BoltText.Shell]::AssocQueryString(0, 2, $type, 'open', $text, [ref]$size)
    if ($answer -eq 0 -and $text.ToString() -eq $installed) { $ours += $type } else { $ask += $type }
}
Write-Output "Windows opens $($ours.Count) types with it."
if ($ask) {
    Write-Output "Windows wants you to confirm BoltText for: $($ask -join ' ')"
    Write-Output 'Settings > Apps > Default apps > BoltText, or: right click on a file > Open with > Choose another app > BoltText > Always'
}
