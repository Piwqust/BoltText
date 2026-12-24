# Puts Letterpin into place for the person who runs this, and makes it the program for text files.
#
#   powershell -ExecutionPolicy Bypass -File install.ps1 [-Exe <Letterpin.exe>] [-NoDefaults]
#
# Before anything is changed, everything it touches is written down in <install folder>\backup; restore.ps1 beside it puts
# that back. Nothing here needs an administrator, and nothing outside HKEY_CURRENT_USER is changed.
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\dist\Letterpin.exe'),
    [string]$Folder = (Join-Path $env:LOCALAPPDATA 'Programs\Letterpin'),
    [switch]$NoDefaults,
    # Another place for a rehearsal.
    [string]$Registry = 'HKCU:\Software',
    [string]$Programs = ([Environment]::GetFolderPath('Programs'))
)
$ErrorActionPreference = 'Stop'

# Left to the programs they have: pages for browsers, tables for Excel, and files that do something when they are opened
# (.bat, .cmd, .reg, .vbs, .sh, .url, .sln ...).
$kinds = [ordered]@{
    'Letterpin.Markdown' = @{ Title = 'Markdown'; Types = '.md .markdown .mdown .mkd .mkdn .mdwn .mdtxt .mdtext .mdx .rmd .qmd' }
    'Letterpin.Text'     = @{ Title = 'Text'; Types = '.txt .text .log .rst .adoc .asciidoc .org .tex .bib .nfo .diz .me .readme .srt .vtt .ass .sub .lrc .diff .patch .po .asc .ttml' }
    'Letterpin.Data'     = @{ Title = 'Data and settings'; Types = '.ini .inf .cfg .conf .config .cnf .properties .env .editorconfig .gitignore .gitattributes .gitmodules .npmrc .toml .yaml .yml .json .jsonc .json5 .jsonl .ndjson .geojson .webmanifest .xml .xsd .xsl .xslt .plist .tsv .tab .lock .props .targets .desktop .service' }
    'Letterpin.Code'     = @{ Title = 'Source code'; Types = '.sql .rs .c .h .cpp .hpp .cc .cxx .hh .cs .java .kt .kts .swift .go .rb .php .pl .pm .lua .r .jl .dart .scala .groovy .gradle .hs .ml .fs .ex .exs .erl .clj .lisp .el .nim .zig .v .d .pas .asm .s .vb .f90 .m .mm .py .pyi .js .mjs .cjs .jsx .tsx .vue .svelte .astro .css .scss .sass .less .styl .ps1 .psm1 .psd1 .bash .zsh .fish .cmake .mk .make .dockerfile .glsl .hlsl .wgsl .vert .frag .proto .graphql .tf .hcl .nix' }
}
$classes = "$Registry\Classes"
$choices = "$Registry\Microsoft\Windows\CurrentVersion\Explorer\FileExts"
$installed = Join-Path $Folder 'Letterpin.exe'
$backup = Join-Path $Folder 'backup'

function Read-Default([string]$key) {
    if (Test-Path -LiteralPath $key) { (Get-Item -LiteralPath $key).GetValue('') } else { $null }
}
function Set-Default([string]$key, [string]$value) {
    if (-not (Test-Path -LiteralPath $key)) { New-Item -Path $key -Force | Out-Null }
    Set-Item -LiteralPath $key -Value $value
}

# ---- what is there now
New-Item -ItemType Directory -Force -Path $backup | Out-Null
$saved = Join-Path $backup 'associations.json'
if (-not (Test-Path -LiteralPath $saved)) {
    $before = foreach ($id in $kinds.Keys) {
        foreach ($type in $kinds[$id].Types.Split(' ')) {
            $class = "$classes\$type"
            [pscustomobject]@{
                type    = $type
                choice  = if (Test-Path -LiteralPath "$choices\$type\UserChoice") { (Get-Item -LiteralPath "$choices\$type\UserChoice").GetValue('ProgId') } else { $null }
                had_key = Test-Path -LiteralPath $class
                class   = Read-Default $class
            }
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
    Set-Default "$classes\$id\DefaultIcon" "$installed,0"
    Set-Default "$classes\$id\shell\open\command" $command
}
$app = "$classes\Applications\Letterpin.exe"
Set-Default "$app\shell\open\command" $command
Set-ItemProperty -LiteralPath $app -Name FriendlyAppName -Value 'Letterpin'
New-Item -Path "$app\SupportedTypes" -Force | Out-Null
$abilities = "$Registry\Letterpin\Capabilities"
New-Item -Path "$abilities\FileAssociations" -Force | Out-Null
Set-ItemProperty -LiteralPath $abilities -Name ApplicationName -Value 'Letterpin'
Set-ItemProperty -LiteralPath $abilities -Name ApplicationDescription -Value 'An editor for Markdown and any other text'
Set-ItemProperty -LiteralPath $abilities -Name ApplicationIcon -Value "$installed,0"
foreach ($id in $kinds.Keys) {
    foreach ($type in $kinds[$id].Types.Split(' ')) {
        Set-ItemProperty -LiteralPath "$app\SupportedTypes" -Name $type -Value ''
        Set-ItemProperty -LiteralPath "$abilities\FileAssociations" -Name $type -Value $id
    }
}
if (-not (Test-Path "$Registry\RegisteredApplications")) { New-Item "$Registry\RegisteredApplications" | Out-Null }
Set-ItemProperty "$Registry\RegisteredApplications" -Name Letterpin -Value 'Software\Letterpin\Capabilities'
Set-Default "$Registry\Microsoft\Windows\CurrentVersion\App Paths\Letterpin.exe" $installed

$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $Programs 'Letterpin.lnk'))
$link.TargetPath = $installed
$link.Description = 'Letterpin'
$link.Save()

$entry = "$Registry\Microsoft\Windows\CurrentVersion\Uninstall\Letterpin"
New-Item -Path $entry -Force | Out-Null
$remove = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $Folder 'restore.ps1')`" -Remove"
@{ DisplayName = 'Letterpin'; DisplayVersion = "$version"; Publisher = 'Letterpin'; DisplayIcon = $installed; InstallLocation = $Folder; UninstallString = $remove }.GetEnumerator() |
    ForEach-Object { Set-ItemProperty -LiteralPath $entry -Name $_.Key -Value $_.Value }
Set-ItemProperty -LiteralPath $entry -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -LiteralPath $entry -Name NoRepair -Value 1 -Type DWord

# ---- the default for text
if (-not $NoDefaults) {
    foreach ($id in $kinds.Keys) {
        foreach ($type in $kinds[$id].Types.Split(' ')) {
            Set-Default "$classes\$type" $id
            $with = "$classes\$type\OpenWithProgids"
            if (-not (Test-Path -LiteralPath $with)) { New-Item -Path $with -Force | Out-Null }
            Set-ItemProperty -LiteralPath $with -Name $id -Value ''
        }
    }
}
Add-Type -Namespace Letterpin -Name Shell -MemberDefinition @'
[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);
[DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
public static extern int AssocQueryString(int flags, int what, string type, string verb, System.Text.StringBuilder text, ref uint size);
'@
[Letterpin.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Write-Output "Letterpin is in $installed"
if ($NoDefaults) { return }

# A program chosen by hand stands above all this, and where several programs know a type, Windows wants the person to
# choose. Neither is touched: such a choice is sealed, and once deleted it could not be put back.
$ours = @(); $ask = @()
foreach ($id in $kinds.Keys) {
    foreach ($type in $kinds[$id].Types.Split(' ')) {
        $size = [uint32]1024
        $text = New-Object System.Text.StringBuilder 1024
        $answer = [Letterpin.Shell]::AssocQueryString(0, 2, $type, 'open', $text, [ref]$size)
        if ($answer -eq 0 -and $text.ToString() -eq $installed) { $ours += $type } else { $ask += $type }
    }
}
Write-Output "Windows opens $($ours.Count) types with it."
if ($ask) {
    Write-Output "Windows wants you to confirm Letterpin for: $($ask -join ' ')"
    Write-Output 'Settings > Apps > Default apps > Letterpin, or: right click on a file > Open with > Choose another app > Letterpin > Always'
}
