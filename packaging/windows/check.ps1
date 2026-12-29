# Installs what bolttext-setup.exe brings, looks at it, and takes it away again: as a rehearsal, in a folder and a place of the
# registry of its own. A BoltText that is installed on this computer is not touched, and no window appears.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\check.ps1 -Setup dist\windows\bolttext-setup.exe
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$Setup = (Resolve-Path -LiteralPath $Setup).Path
$place = "Software\BoltTextRehearsal$PID"
$key = "HKCU:\$place"
$work = Join-Path ([IO.Path]::GetTempPath()) "bolttext-rehearsal-$PID"
$folder = Join-Path $work 'Programs\BoltText'
$menu = Join-Path $work 'Menu'
$classes = "$key\Classes"
# Beside the folder: it goes too, and what a failure has said has to stay.
$log = "$work.log"

function Get-Value([string]$path, [string]$name) {
    if (Test-Path -LiteralPath $path) { (Get-Item -LiteralPath $path).GetValue($name, $null, 'DoNotExpandEnvironmentNames') }
}
function Assert-Same($is, $want, [string]$what) {
    if ("$is" -ne "$want") { throw "$what is '$is' and not '$want'" }
}
function Invoke-Quiet([string]$program, [string[]]$more) {
    $words = $more + @('--root', "`"$work`"", '--registry', $place, '--log', "`"$log`"", '--lang', 'en')
    $run = Start-Process -FilePath $program -ArgumentList $words -PassThru -Wait -WindowStyle Hidden
    if ($run.ExitCode) { throw "$program ended with $($run.ExitCode): $(Get-Content -LiteralPath $log -Raw -ErrorAction SilentlyContinue)" }
}
# Every kind of file has an icon, and Windows itself takes it out of the program in all the sizes it shows.
function Assert-Icons([string]$exe) {
    Add-Type -Namespace BoltText -Name Icons -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern uint PrivateExtractIconsW(string file, int index, int width, int height, IntPtr[] icons, uint[] ids, uint count, uint flags);
[DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr icon);
[DllImport("user32.dll")] public static extern bool GetIconInfo(IntPtr icon, out Info info);
[DllImport("gdi32.dll")] public static extern int GetObject(IntPtr thing, int size, out Picture picture);
[DllImport("gdi32.dll")] public static extern int GetBitmapBits(IntPtr bitmap, int size, byte[] bits);
[DllImport("gdi32.dll")] public static extern bool DeleteObject(IntPtr thing);
public struct Info { public bool Icon; public int X; public int Y; public IntPtr Mask; public IntPtr Color; }
public struct Picture { public int Type; public int Width; public int Height; public int Row; public short Planes; public short Depth; public IntPtr Bits; }
// How wide it is and how many of its dots are seen. Zero: there is no such icon.
public static int[] Look(string file, int index, int side) {
    IntPtr[] icons = new IntPtr[1]; uint[] ids = new uint[1]; Info info; Picture picture;
    if (PrivateExtractIconsW(file, index, side, side, icons, ids, 1, 0) != 1 || icons[0] == IntPtr.Zero) return new int[] { 0, 0 };
    GetIconInfo(icons[0], out info);
    GetObject(info.Color, Marshal.SizeOf(typeof(Picture)), out picture);
    byte[] bits = new byte[picture.Row * picture.Height];
    GetBitmapBits(info.Color, bits.Length, bits);
    int seen = 0;
    for (int at = 3; at < bits.Length; at += 4) if (bits[at] > 200) seen++;
    DeleteObject(info.Color); DeleteObject(info.Mask); DestroyIcon(icons[0]);
    return new int[] { picture.Width, seen };
}
'@
    $count = 0
    foreach ($kind in Get-ChildItem -LiteralPath $classes | Where-Object { $_.PSChildName -like 'BoltText.*' }) {
        $from = Get-Value "$classes\$($kind.PSChildName)\DefaultIcon" ''
        $program, $index = $from -split ',(?=-\d+$)'
        Assert-Same $program $exe "The icon of $($kind.PSChildName)"
        foreach ($side in 16, 20, 24, 32, 48, 256) {
            $wide, $seen = [BoltText.Icons]::Look($exe, [int]$index, $side)
            # A page covers more than half of its picture.
            if ($wide -ne $side -or $seen -lt $side * $side / 2) { throw "$($kind.PSChildName) has no icon of $side dots: $from, $wide wide, $seen dots" }
        }
        $count++
    }
    if ($count -lt 140) { throw "Only $count kinds of files have an icon" }
    Write-Output "$count kinds of files have their icons."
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
    $current = "$key\Microsoft\Windows\CurrentVersion"
    foreach ($made in "$key\RegisteredApplications", "$current\App Paths", "$current\Uninstall", "$classes\Applications") { New-Item -Path $made -Force | Out-Null }
    $before = Get-Everything

    # An older BoltText is there, as Inno Setup made it. A script calls the installer as it called that one, and names no choices:
    # those of the older one stay.
    $exe = Join-Path $folder 'BoltText.exe'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    foreach ($file in 'BoltText.exe', 'unins000.exe', 'unins000.dat') { Set-Content -LiteralPath (Join-Path $folder $file) -Value 'an older one' }
    $inno = "$current\Uninstall\{7C0B7E55-3C0E-4C0B-9A5F-6A1F2B7D4E91}_is1"
    New-Item -Path $inno -Force | Out-Null
    @{ DisplayVersion = '0.4.0'; InstallLocation = "$folder\"; 'Inno Setup: Selected Tasks' = 'code' }.GetEnumerator() |
        ForEach-Object { Set-ItemProperty -LiteralPath $inno -Name $_.Key -Value $_.Value }
    Invoke-Quiet $Setup @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
    if ((Test-Path -LiteralPath $inno) -or (Test-Path -LiteralPath (Join-Path $folder 'unins000.exe'))) { throw 'The traces of Inno Setup are still there' }
    Assert-Same (Get-Value "$classes\.rs" '') 'BoltText.rs' 'The program for .rs'
    Assert-Same (Get-Value "$classes\.txt" '') 'txtfile' 'The program for .txt, which was not wanted,'
    Assert-Same (Get-Value "$key\Environment" 'Path') '%USERPROFILE%\bin;C:\tools' 'The path'

    # Then an update with other choices.
    Invoke-Quiet $Setup @('--update', '--texts', 'on', '--code', 'off', '--path', 'on')
    foreach ($file in $exe, (Join-Path $folder 'LICENSE.txt'), (Join-Path $folder 'THIRD-PARTY-NOTICES.md'), (Join-Path $menu 'BoltText.lnk')) {
        if (-not (Test-Path -LiteralPath $file)) { throw "$file is missing" }
    }
    Assert-Same (Get-Value "$classes\.txt" '') 'BoltText.txt' 'The program for .txt'
    Assert-Same (Get-Value "$classes\.md" '') 'BoltText.md' 'The program for .md'
    Assert-Same (Get-Value "$classes\.rs" '') '' 'The program for .rs, which is not wanted any more,'
    # The kinds of BoltText 0.4 stay for those who chose them by hand.
    foreach ($kind in 'BoltText.rs', 'BoltText.Code') { Assert-Same (Get-Value "$classes\$kind\shell\open\command" '') "`"$exe`" `"%1`"" 'The command' }
    Assert-Same (Get-Value "$key\BoltText\Capabilities\FileAssociations" '.rs') 'BoltText.rs' 'What Windows is told about .rs'
    Assert-Icons $exe
    Assert-Same (Get-Value "$key\Environment" 'Path') "%USERPROFILE%\bin;C:\tools;$folder" 'The path'
    Assert-Same (Get-Value "$current\Uninstall\BoltText" 'InstallLocation') $folder 'The entry in the settings of Windows'
    $said = & $exe --version | Out-String
    if ($said -notmatch 'BoltText \d+\.\d+\.\d+') { throw "It says: $said" }

    # Somebody has chosen another program for one of them since.
    Set-Item -LiteralPath "$classes\.md" -Value 'another.editor'
    # As Windows does it: the installer in the folder takes that folder away, with itself in it.
    Invoke-Quiet (Join-Path $folder 'bolttext-setup.exe') @('--uninstall', '--quiet')
    for ($n = 0; $n -lt 100 -and (Test-Path -LiteralPath $folder); $n++) { Start-Sleep -Milliseconds 100 }
    if (Test-Path -LiteralPath $folder) { throw "$folder is still there" }
    if (Test-Path -LiteralPath (Join-Path $menu 'BoltText.lnk')) { throw 'The shortcut is still there' }
    Assert-Same (Get-Value "$classes\.md" '') 'another.editor' 'The program for .md that somebody has chosen'
    Remove-Item -LiteralPath "$classes\.md" -Recurse
    Assert-Same (Get-Everything) $before 'The registry afterwards'
    Write-Output 'It installs, updates and goes, and everything is as it was.'
} finally {
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
    Remove-Item -LiteralPath $work, $log -Recurse -Force -ErrorAction SilentlyContinue
}
