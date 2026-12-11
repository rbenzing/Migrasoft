# Run only in a disposable Windows 11 x64 VM using separately built lab binaries.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][switch]$DisposableVm,
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z]$')][string]$DriveLetter,
    [Parameter(Mandatory)][string]$TrustedBinaryDirectory,
    [Parameter(Mandatory)][string]$EvidenceDirectory,
    [switch]$FailureCleanup,
    [ValidateSet('Allow','Deny')][string]$CallerAccess,
    [ValidateRange(60,3600)][int]$TimeoutSeconds = 900
)

$ErrorActionPreference = 'Stop'
if ($FailureCleanup -and $CallerAccess) { throw 'Choose one acceptance scenario per run' }
if (!$DisposableVm -or $env:OS -ne 'Windows_NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Explicit disposable Windows 11 x64 VM confirmation is required'
}
$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (!$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run the acceptance script in an elevated lab shell'
}
$build = [int](Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuildNumber
if ($build -lt 22000) { throw 'Windows 11 is required' }
$drive = $DriveLetter.ToUpperInvariant() + ':\'
$volume = [System.IO.DriveInfo]::new($drive)
if (!$volume.IsReady -or $volume.DriveType -ne 'Fixed' -or $volume.DriveFormat -ne 'NTFS') {
    throw 'The fixture requires a ready fixed NTFS volume'
}

$binaryDirectory = (Get-Item -LiteralPath $TrustedBinaryDirectory)
if (!$binaryDirectory.PSIsContainer -or ($binaryDirectory.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Use an ordinary trusted administrator-only binary directory'
}
$binaryNames = @('vss-lab.exe', 'vss_repository_lab.exe')
function Get-BinaryHashes {
    $hashes = [ordered]@{}
    foreach ($name in $binaryNames) {
        $item = Get-Item -LiteralPath (Join-Path $binaryDirectory.FullName $name)
        if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Expected an ordinary lab executable: $name"
        }
        $hashes[$name] = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash
    }
    return $hashes
}

function Get-LabInventory {
    $snapshotIds = @(Get-CimInstance -Namespace root/cimv2 -ClassName Win32_ShadowCopy -OperationTimeoutSec 30 | ForEach-Object {
        ([guid]::Parse([string]$_.ID)).ToString('D')
    } | Sort-Object)
    $fixtures = @(Get-ChildItem -LiteralPath $drive -Force | Where-Object {
        $_.Name.StartsWith('Migrasoft-VSS-Lab-', [StringComparison]::OrdinalIgnoreCase)
    } | ForEach-Object { $_.Name } | Sort-Object)
    return [ordered]@{ snapshot_ids = $snapshotIds; fixtures = $fixtures }
}

$parent = Get-Item -LiteralPath $EvidenceDirectory
if (!$parent.PSIsContainer) { throw 'Evidence directory must already exist' }
$run = Join-Path $parent.FullName ('vss-acceptance-' + [guid]::NewGuid().ToString('N'))
New-Item -Path $run -ItemType Directory | Out-Null
$result = [ordered]@{
    status = 'FAIL_OR_BLOCKED'
    started_utc = [DateTime]::UtcNow.ToString('o')
    windows_build = $build
    architecture = $env:PROCESSOR_ARCHITECTURE
    volume = $drive
    wrapper_sha256 = (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash
    binary_sha256 = $null
    binary_sha256_after = $null
    before = $null
    after = $null
    requester_pid = $null
    exit_code = $null
    timed_out = $false
    errors = @()
}
$mode = '--repository-lab'
$expectedExitCode = 0
$outcomeMarker = $null
if ($FailureCleanup) {
    $mode = '--cleanup-failure-lab'
    $expectedExitCode = 10
    $outcomeMarker = 'Injected synthetic capture refusal reached.'
} elseif ($CallerAccess -eq 'Allow') {
    $mode = '--caller-access-lab'
    $outcomeMarker = 'Limited token listed and read the verified synthetic shadow fixture.'
} elseif ($CallerAccess -eq 'Deny') {
    $mode = '--caller-denial-lab'
    $outcomeMarker = 'Limited token denied at the protected shadow fixture before any content read.'
}
$result.requester_mode = $mode
$result.expected_exit_code = $expectedExitCode
$process = $null
try {
    $result.binary_sha256 = Get-BinaryHashes
    $result.before = Get-LabInventory
    $stdout = Join-Path $run 'stdout.txt'
    $process = Start-Process -FilePath (Join-Path $binaryDirectory.FullName 'vss-lab.exe') `
        -ArgumentList @($mode, $drive) -WorkingDirectory $binaryDirectory.FullName `
        -RedirectStandardOutput $stdout `
        -RedirectStandardError (Join-Path $run 'stderr.txt') -PassThru
    $result.requester_pid = $process.Id
    if (!$process.WaitForExit($TimeoutSeconds * 1000)) {
        $result.timed_out = $true
        throw 'The VSS requester exceeded the lab timeout. The requester may still be running.'
    }
    $result.exit_code = $process.ExitCode
    if ($result.exit_code -ne $expectedExitCode) {
        throw "VSS requester exit code $($result.exit_code) did not match $expectedExitCode"
    }
    if ($null -ne $outcomeMarker) {
        $messages = @(Get-Content -LiteralPath $stdout)
        if ($outcomeMarker -cnotin $messages -or
            'Lab requester cleanup returned success. Verify snapshot inventory separately.' -cnotin $messages) {
            throw 'Requester output did not confirm the expected outcome and cleanup'
        }
    }
} catch {
    $result.errors += $_.Exception.Message
} finally {
    if ($null -ne $process) { $process.Dispose() }
    if ($null -ne $result.before) {
        try {
            $result.after = Get-LabInventory
            $beforeJson = ConvertTo-Json -InputObject $result.before -Compress
            $afterJson = ConvertTo-Json -InputObject $result.after -Compress
            if ($beforeJson -cne $afterJson) {
                $result.errors += 'Shadow snapshot or synthetic fixture inventory changed'
            }
        } catch { $result.errors += 'Final inventory: ' + $_.Exception.Message }
    }
    if ($null -ne $result.binary_sha256) {
        try {
            $result.binary_sha256_after = Get-BinaryHashes
            $beforeHashes = ConvertTo-Json -InputObject $result.binary_sha256 -Compress
            $afterHashes = ConvertTo-Json -InputObject $result.binary_sha256_after -Compress
            if ($beforeHashes -cne $afterHashes) {
                $result.errors += 'Lab executable hashes changed'
            }
        } catch { $result.errors += 'Final executable hashes: ' + $_.Exception.Message }
    }
    if ($result.errors.Count -eq 0 -and $null -ne $result.after -and
        $null -ne $result.exit_code -and $result.exit_code -eq $expectedExitCode) {
        $result.status = 'PASS'
    }
    $result.finished_utc = [DateTime]::UtcNow.ToString('o')
    $result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
}
Write-Output "VSS lab evidence: $run"
if ($result.status -ne 'PASS') { throw ($result.errors -join [Environment]::NewLine) }
