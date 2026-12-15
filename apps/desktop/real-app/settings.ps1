# The Windows settings that the run between two PCs carries from one to the other.
#
#   -Mode set       on the old PC: give four settings and the desktop picture
#                   values that a new PC does not have
#   -Mode differ    on the new PC, before the restore: check that it has other values,
#                   so that finding the old PC's afterwards means they were carried
#   -Mode carried   on the new PC, after the restore: check that it has the old PC's
#
# Only where CI is set: `set` changes the desktop it runs on.
param(
    [Parameter(Mandatory)] [ValidateSet('set', 'differ', 'carried')] [string] $Mode,
    # The picture file that the old PC shows on its desktop.
    [Parameter(Mandatory)] [string] $Picture
)
$ErrorActionPreference = 'Stop'
# On a CI job's summary page too, so that the reason can be read without the job's log.
trap { if ($env:GITHUB_ACTIONS) { "::error::$("$_" -replace '\r?\n', '%0A')" }; break }
if (-not $env:CI) { throw 'This is for a PC that is thrown away afterwards, so it runs only where CI is set.' }

$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$settings = @(
    @{ Name = 'Short date format'; Key = 'HKCU:\Control Panel\International'; Value = 'sShortDate'; Data = 'yyyy-MM-dd'; Kind = 'String' }
    @{ Name = 'Taskbar alignment'; Key = $advanced; Value = 'TaskbarAl'; Data = 0; Kind = 'DWord' }
    @{ Name = 'File name extensions'; Key = $advanced; Value = 'HideFileExt'; Data = 0; Kind = 'DWord' }
    @{ Name = 'Light app theme'; Key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'; Value = 'AppsUseLightTheme'; Data = 0; Kind = 'DWord' }
)
$Picture = (Resolve-Path $Picture).Path
$pictureHash = (Get-FileHash $Picture -Algorithm SHA256).Hash

function Read-Setting($setting) {
    (Get-ItemProperty -Path $setting.Key -Name $setting.Value -ErrorAction SilentlyContinue).($setting.Value)
}

# The file Windows shows on the desktop, as SHA-256, or nothing for a plain desktop.
function Read-PictureHash {
    $shown = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
    if ($shown -and (Test-Path -LiteralPath $shown)) { (Get-FileHash -LiteralPath $shown -Algorithm SHA256).Hash }
}

if ($Mode -eq 'set') {
    foreach ($setting in $settings) {
        if (-not (Test-Path $setting.Key)) { New-Item -Path $setting.Key -Force | Out-Null }
        New-ItemProperty -Path $setting.Key -Name $setting.Value -Value $setting.Data -PropertyType $setting.Kind -Force | Out-Null
    }
    Add-Type -Namespace Migrasoft -Name Desktop -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern bool SystemParametersInfo(uint action, uint size, string value, uint flags);
'@
    # SPI_SETDESKWALLPAPER, kept in the user's profile and told to running programs.
    if (-not [Migrasoft.Desktop]::SystemParametersInfo(20, 0, $Picture, 3)) { throw 'Windows did not set the desktop picture.' }
}

$wrong = @()
$found = @()
foreach ($setting in $settings) {
    $now = Read-Setting $setting
    $found += "{0}: {1}" -f $setting.Name, $(if ($null -eq $now) { '(no value)' } else { $now })
    $same = $null -ne $now -and "$now" -eq "$($setting.Data)"
    if ($Mode -eq 'differ' -and $same) { $wrong += "$($setting.Name) is already $($setting.Data) on this PC." }
    if ($Mode -ne 'differ' -and -not $same) { $wrong += "$($setting.Name) is not $($setting.Data)." }
}
$shown = Read-PictureHash
$found += "Desktop picture: $(if ($shown) { $shown.Substring(0, 12) } else { '(none)' })"
if ($Mode -eq 'differ' -and $shown -eq $pictureHash) { $wrong += 'The desktop picture is already the old PC''s.' }
if ($Mode -ne 'differ' -and $shown -ne $pictureHash) { $wrong += 'The desktop picture is not the old PC''s.' }

$found = "Windows build $([Environment]::OSVersion.Version.Build). $($found -join '; ')."
$found
if ($wrong) { throw "$($wrong -join ' ') $found" }
if ($env:GITHUB_ACTIONS) { "::notice::As expected for '$Mode'. $found" }
