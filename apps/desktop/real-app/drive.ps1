# Adds a drive of its own to this PC, from a virtual disk file, for a run of the
# real app: a stand-in for a USB stick, with the file system a stick would have.
#
#   ./drive.ps1 -File C:\stick.vhdx -Letter M -FileSystem fat32 -SizeMB 8192
#
# Only where CI is set: it changes the PC it runs on.
param(
    [Parameter(Mandatory)] [string] $File,
    [Parameter(Mandatory)] [ValidatePattern('^[D-Z]$')] [string] $Letter,
    [Parameter(Mandatory)] [ValidateSet('fat32', 'exfat', 'ntfs')] [string] $FileSystem,
    [Parameter(Mandatory)] [int] $SizeMB
)
$ErrorActionPreference = 'Stop'
# On a CI job's summary page too, so that the reason can be read without the job's log.
trap { if ($env:GITHUB_ACTIONS) { "::error::$("$_" -replace '\r?\n', '%0A')" }; break }
if (-not $env:CI) { throw 'This adds a drive to the PC it runs on, so it runs only where CI is set.' }

$steps = Join-Path ([IO.Path]::GetTempPath()) 'migrasoft-drive.txt'
@"
create vdisk file="$File" maximum=$SizeMB type=expandable
select vdisk file="$File"
attach vdisk
create partition primary
format fs=$FileSystem quick label=MIGRASOFT
assign letter=$Letter
"@ | Set-Content -Path $steps -Encoding ascii
diskpart /s $steps
if ($LASTEXITCODE -ne 0) { throw "diskpart ended with $LASTEXITCODE." }

$volume = Get-Volume -DriveLetter $Letter
if ($volume.FileSystem -ne $FileSystem) { throw "Drive ${Letter}: is $($volume.FileSystem), not $FileSystem." }
"Drive ${Letter}: is ready: $($volume.FileSystem), $([math]::Round($volume.SizeRemaining / 1MB)) MB free."
