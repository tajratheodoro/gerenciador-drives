# Windows PowerShell 5.1. Only the final JSON goes to stdout.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$entries = [Collections.Generic.List[object]]::new()
$warnings = [Collections.Generic.List[string]]::new()
$libraries = @{}
$seen = @{}
$drives = @{}
foreach ($drive in [IO.DriveInfo]::GetDrives()) {
    if ($drive.DriveType -in 'Fixed','Removable') { $drives[$drive.Name] = $true }
}

function Warn-Partial($source) {
    $message = "Inventário parcial de $source."
    if (!$warnings.Contains($message)) { $warnings.Add($message) }
}

# Check each component before descending. Never resolve a provider path, UNC,
# alternate data stream, junction, symlink or cloud placeholder.
function Local-Path([string]$value) {
    $value = $value.Trim().Trim('"').Replace('/', '\')
    if ($value -notmatch '^[a-z]:\\[^:*?"<>|]*$' -or !$drives[$value.Substring(0,3)]) { return $null }
    try {
        $full = [IO.Path]::GetFullPath($value)
        $current = $full.Substring(0,3)
        foreach ($part in $full.Substring(3).Split('\')) {
            if (!$part) { continue }
            $current = [IO.Path]::Combine($current, $part)
            # ReparsePoint, Offline, RecallOnOpen, RecallOnDataAccess
            if ([int][IO.File]::GetAttributes($current) -band 0x441400) { return $null }
        }
        return $current
    } catch { return $null }
}

try { Add-Type -AssemblyName System.Drawing } catch { Warn-Partial 'ícones' }
function Read-Icon([string]$value) {
    $file = Local-Path ($value -replace ',\s*-?\d+\s*$','')
    if (!$file -or ![IO.File]::Exists($file)) { return $null }
    $image = $icon = $canvas = $graphics = $stream = $null
    try {
        $ext = [IO.Path]::GetExtension($file)
        if ($ext -in '.exe','.dll','.ico') {
            $icon = [Drawing.Icon]::ExtractAssociatedIcon($file)
            $image = $icon.ToBitmap()
        } elseif ($ext -eq '.png' -and [IO.FileInfo]::new($file).Length -le 2MB) {
            $image = [Drawing.Image]::FromFile($file)
        } else { return $null }
        $canvas = [Drawing.Bitmap]::new(32,32)
        $graphics = [Drawing.Graphics]::FromImage($canvas)
        $graphics.DrawImage($image,0,0,32,32)
        $stream = [IO.MemoryStream]::new()
        $canvas.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
        return 'data:image/png;base64,' + [Convert]::ToBase64String($stream.ToArray())
    } catch { return $null } finally {
        foreach ($resource in $stream,$graphics,$canvas,$image,$icon) {
            if ($resource) { $resource.Dispose() }
        }
    }
}

function Add-Entry($id,$name,$source,$game,$version,$path,$bytes,$logo) {
    if (!$name -or $seen["$source|$id|$path"]) { return }
    $seen["$source|$id|$path"] = $true
    $entries.Add(@{
        id=$id; name=$name; source=$source; game=$game; version=$version
        path=$path; bytes=$bytes; icon=(Read-Icon $logo)
    })
}

function Read-Registry($hive,$view,$scope) {
    $base = $steam = $root = $null
    try {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive,$view)
        $steam = $base.OpenSubKey('Software\Valve\Steam')
        if ($steam) {
            $dir = Local-Path $steam.GetValue($(if ($scope -eq 'HKCU') {'SteamPath'} else {'InstallPath'}))
            if ($dir) { $libraries[$dir] = $true }
        }
        $root = $base.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall')
        if (!$root) { return }
        foreach ($key in $root.GetSubKeyNames()) {
            $app = $null
            try {
                $app = $root.OpenSubKey($key)
                if (!$app -or $app.GetValue('SystemComponent') -eq 1) { continue }
                $name = $app.GetValue('DisplayName') -as [string]
                if (!$name) { continue }
                $game = $key -match '^Steam App ([0-9]+)$'
                $id = if ($game) { 'steam:' + $Matches[1] }
                      elseif ($scope -eq 'HKCU') { "reg:HKCU:$key" }
                      else { 'reg:HKLM:' + $view + ':' + $key }
                $path = Local-Path $app.GetValue('InstallLocation')
                if ($path -and ![IO.Directory]::Exists($path)) { $path = $null }
                $kb = $app.GetValue('EstimatedSize') -as [long]
                $bytes = if ($kb -gt 0 -and $kb -le 8796093022207) { $kb * 1024 }
                $version = $app.GetValue('DisplayVersion') -as [string]
                Add-Entry $id $name Registro $game $version $path $bytes $app.GetValue('DisplayIcon')
            } catch { Warn-Partial Registro } finally { if ($app) { $app.Dispose() } }
        }
    } catch { Warn-Partial Registro } finally {
        foreach ($k in $root,$steam,$base) { if ($k) { $k.Dispose() } }
    }
}
foreach ($view in 'Registry64','Registry32') {
    Read-Registry CurrentUser $view HKCU
    Read-Registry LocalMachine $view HKLM
}

function Read-Vdf($file) {
    $safe = Local-Path $file
    if (!$safe -or [IO.FileInfo]::new($safe).Length -gt 4MB) { Warn-Partial Steam; return $null }
    return [IO.File]::ReadAllText($safe)
}
foreach ($dir in @($libraries.Keys)) {
    try {
        $vdf = Read-Vdf "$dir\steamapps\libraryfolders.vdf"
        foreach ($match in [regex]::Matches($vdf,'(?im)^\s*"(?:path|\d+)"\s+"([a-z]:[\\/][^"]+)"')) {
            $lib = Local-Path $match.Groups[1].Value.Replace('\\','\')
            if ($lib) { $libraries[$lib] = $true } else { Warn-Partial Steam }
        }
    } catch { Warn-Partial Steam }
}
foreach ($dir in $libraries.Keys) {
    try {
        $folder = Local-Path "$dir\steamapps"
        if (!$folder) { Warn-Partial Steam; continue }
        foreach ($file in [IO.Directory]::EnumerateFiles($folder,'appmanifest_*.acf')) {
            try {
                $acf = Read-Vdf $file
                $fields = @{}
                foreach ($match in [regex]::Matches($acf,'(?im)^\s*"(appid|name|installdir|SizeOnDisk|buildid)"\s+"([^"\r\n]+)"')) {
                    $fields[$match.Groups[1].Value] = $match.Groups[2].Value
                }
                if ($fields.appid -notmatch '^[0-9]+$' -or !$fields.name -or
                    $fields.installdir -notmatch '^[^\\/:]+$' -or $fields.installdir -in '.','..') {
                    Warn-Partial Steam
                    continue
                }
                $path = Local-Path "$folder\common\$($fields.installdir)"
                $bytes = $fields.SizeOnDisk -as [long]
                if ($bytes -le 0 -or $bytes -gt 9007199254740991) { $bytes = $null }
                Add-Entry ('steam:' + $fields.appid) $fields.name Steam $true $fields.buildid $path $bytes $null
            } catch { Warn-Partial Steam }
        }
    } catch { Warn-Partial Steam }
}

try {
    $manager = [Windows.Management.Deployment.PackageManager,Windows.Management.Deployment,ContentType=WindowsRuntime]::new()
    foreach ($package in $manager.FindPackagesForUser('')) {
        try {
            if ($package.IsFramework -or $package.IsResourcePackage) { continue }
            $name = $package.Id.Name
            $path = $logo = $null
            try { if ($package.DisplayName) { $name = $package.DisplayName } } catch {}
            try { $path = Local-Path $package.InstalledLocation.Path } catch { Warn-Partial AppX }
            try { if ($package.Logo.IsFile) { $logo = $package.Logo.LocalPath } } catch {}
            $v = $package.Id.Version
            $version = $v.Major,$v.Minor,$v.Build,$v.Revision -join '.'
            Add-Entry ('appx:' + $package.Id.FamilyName) $name AppX $false $version $path $null $logo
        } catch { Warn-Partial AppX }
    }
} catch { Warn-Partial AppX }
[Console]::Write((ConvertTo-Json -InputObject @{entries=$entries.ToArray();warnings=$warnings.ToArray()} -Depth 4 -Compress))
