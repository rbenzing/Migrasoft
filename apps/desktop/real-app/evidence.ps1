# Copies what the installed app wrote about its runs into a folder that the job
# keeps: its log, and the reports it saved on the desktop.
#
#   ./evidence.ps1 -Into ..\..\evidence
param([Parameter(Mandatory)] [string] $Into)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $Into | Out-Null
$found = @(Get-ChildItem (Join-Path $env:LOCALAPPDATA 'org.migrasoft.app\logs') -Filter '*.log' -ErrorAction SilentlyContinue) +
    @(Get-ChildItem ([Environment]::GetFolderPath('Desktop')) -Filter 'Migrasoft * report*.txt' -ErrorAction SilentlyContinue)
foreach ($file in $found) {
    Copy-Item -LiteralPath $file.FullName -Destination $Into
    "--- $($file.Name)"
    Get-Content -LiteralPath $file.FullName
    # The log is short: on the job's summary page too, where it can be read without the job's log.
    if ($env:GITHUB_ACTIONS -and $file.Extension -eq '.log') {
        "::notice::$((Get-Content -LiteralPath $file.FullName) -join '%0A')"
    }
}
if (-not $found) { 'The app left no log and no report.' }
