# Execute non-destructive build/QA gates on an isolated Windows 11 x64 developer VM.
# Does not execute native live migration, install MSI packages, create VSS snapshots or sign.
[CmdletBinding()]
param([switch]$Mutation, [switch]$VisualCompare, [switch]$PrepareDependencies, [switch]$SkipPortableBuild, [switch]$VssLabBuild, [switch]$ReleaseEvidence)
$ErrorActionPreference='Stop'
if($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64'){throw 'Windows 11 x64 native lab required'}
$principal=[Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Run the build and test harness as a non-elevated user on a disposable Windows lab'}
$root=Split-Path -Parent $PSScriptRoot
if(-not (Get-Command python -ErrorAction SilentlyContinue)){throw 'Python 3.11+ is required for source-bound evidence collection'}
if($ReleaseEvidence){
    if(!$Mutation -or !$VisualCompare -or !$VssLabBuild -or $SkipPortableBuild){throw 'ReleaseEvidence requires Mutation, VisualCompare, VssLabBuild and a portable build'}
    foreach($name in @('Cargo.lock','apps/desktop/package-lock.json','apps/desktop/src-tauri/Cargo.lock')){
        if(!(Test-Path -LiteralPath (Join-Path $root $name) -PathType Leaf)){throw "ReleaseEvidence requires reviewed source lockfile: $name"}
    }
}
$evidence=Join-Path $root ('qa\native-'+[DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Path $evidence | Out-Null
$results=[System.Collections.Generic.List[object]]::new()
$evidenceTool=Join-Path $root 'scripts\release-evidence.py'
& python $evidenceTool snapshot --evidence $evidence
if($LASTEXITCODE -ne 0){throw 'Could not fingerprint original source'}

function Gate([string]$Name,[string]$Directory,[string]$Executable,[string[]]$Arguments){
    $log=Join-Path $evidence ($Name+'.txt');$code=-1;$note=''
    Push-Location $Directory
    try {
        if(-not (Get-Command $Executable -ErrorAction SilentlyContinue)){throw "$Executable unavailable"}
        # Explicitly collect exit status; external stderr is part of evidence.
        $old=$ErrorActionPreference;$ErrorActionPreference='Continue'
        try { & $Executable @Arguments *> $log; $code=$LASTEXITCODE } finally {$ErrorActionPreference=$old}
    }catch{$note=$_.Exception.Message;$note | Out-File $log -Append}finally{Pop-Location}
    $results.Add([pscustomobject]@{gate=$Name;exit_code=$code;status=$(if($code -eq 0){'PASS'}else{'FAIL_OR_BLOCKED'});note=$note;log=$log})
}
$desktop=Join-Path $root 'apps\desktop'
# Record the actual source identity before generating dependency files or artifacts.
# The source ZIP may not contain a Git checkout; hash the critical inputs directly.
$windows=Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$identity=@{utc=[DateTime]::UtcNow.ToString('o');os=[Environment]::OSVersion.VersionString;architecture=$env:PROCESSOR_ARCHITECTURE;build=[int]$windows.CurrentBuildNumber;edition=[string]$windows.EditionID;releaseEvidence=[bool]$ReleaseEvidence;visualCompare=[bool]$VisualCompare;mutation=[bool]$Mutation;inputs=@()}
if($identity.build -lt 22000){throw 'Windows 11 required'}
if($ReleaseEvidence -and $identity.edition -notin @('Core','CoreSingleLanguage','CoreCountrySpecific','Professional')){throw 'ReleaseEvidence must run on Windows 11 Home or Pro'}

$inputNames=@('Cargo.toml','docs/PHASE-TRACKER.md','qa/release-blockers.csv','apps/desktop/package.json','apps/desktop/src-tauri/Cargo.toml')
foreach($name in $inputNames){$identity.inputs+=@{file=$name;sha256=(Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash}}
$identity | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 (Join-Path $evidence 'source-identity.json')
Gate 'node-version' $desktop 'node' @('--version')
Gate 'npm-version' $desktop 'npm.cmd' @('--version')
if($PrepareDependencies){
    # Explicit network opt-in; the resulting lockfile is lab evidence, not yet an approved release dependency set.
    if(Test-Path -LiteralPath (Join-Path $desktop 'package-lock.json')){Gate 'npm-dependencies' $desktop 'npm.cmd' @('ci','--no-audit','--no-fund')}
    else{Gate 'npm-dependencies' $desktop 'npm.cmd' @('install','--no-audit','--no-fund')}
    Gate 'playwright-browser' $desktop 'npx.cmd' @('--no-install','playwright','install','chromium')
}else{$results.Add([pscustomobject]@{gate='dependency-preparation';status='NOT_RUN';note='Preinstalled dependencies required; opt in with -PrepareDependencies'})}
Gate 'rust-version' $root 'rustc' @('--version')
$locked=@();if($ReleaseEvidence){$locked=@('--locked')}
Gate 'rust-tests' $root 'cargo' (@('test','--workspace')+$locked)
Gate 'rust-clippy' $root 'cargo' (@('clippy','--workspace','--all-targets')+$locked+@('--','-D','warnings'))
Gate 'desktop-build' $desktop 'npm.cmd' @('run','build')
Gate 'tauri-broker-check' $desktop 'cargo' (@('check','--manifest-path','src-tauri/Cargo.toml','--features','broker-lab')+$locked)
if(!$SkipPortableBuild){
    # Fresh per-run build target prevents a stale EXE from being accepted as new evidence.
    $oldTarget=$env:CARGO_TARGET_DIR;$env:CARGO_TARGET_DIR=Join-Path $evidence 'portable-target'
    try {
        Gate 'portable-build' $desktop 'npm.cmd' @('run','tauri','--','build','--no-bundle')
        $build=$results | Where-Object gate -eq 'portable-build' | Select-Object -Last 1
        $exe=Join-Path $env:CARGO_TARGET_DIR 'release\migrasoft.exe'
        if($build.status -eq 'PASS' -and (Test-Path -LiteralPath $exe -PathType Leaf)){
            Get-FileHash -LiteralPath $exe -Algorithm SHA256 | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $evidence 'portable-exe-hash.json')
        } elseif($build.status -eq 'PASS'){
            $results.Add([pscustomobject]@{gate='portable-artifact';status='FAIL_OR_BLOCKED';note='Build returned success but expected executable was not found'})
        }
    } finally {if($null -eq $oldTarget){Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue}else{$env:CARGO_TARGET_DIR=$oldTarget}}
}else{$results.Add([pscustomobject]@{gate='portable-build';status='NOT_RUN';note='Skipped by explicit option'})}
if($VssLabBuild){Gate 'vss-lab-build' $root 'powershell.exe' @('-NoProfile','-File','labs/vss/build-repository-lab.ps1')}
else{$results.Add([pscustomobject]@{gate='vss-lab-build';status='NOT_RUN';note='Use -VssLabBuild in an x64 MSVC developer shell; no snapshots executed'})}
if($VisualCompare){$env:MIGRASOFT_COMPARE_VISUAL='1'}else{Remove-Item Env:MIGRASOFT_COMPARE_VISUAL -ErrorAction SilentlyContinue}
# A fresh test server is mandatory; never reuse an unrelated local application.
$oldCI=$env:CI;$env:CI='true'
try {Gate 'browser-ui' $desktop 'npm.cmd' @('run','test:ui')}
finally {if($null -eq $oldCI){Remove-Item Env:CI -ErrorAction SilentlyContinue}else{$env:CI=$oldCI}}

if($Mutation){Gate 'mutation-rust' $root 'cargo' @('mutants','--workspace','--timeout','120')}
else{$results.Add([pscustomobject]@{gate='mutation-rust';status='NOT_RUN';note='Run with -Mutation; cargo-mutants must be installed'})}
$results.Add([pscustomobject]@{gate='manual-windows-and-hardware-acceptance';status='NOT_RUN';note='See phase tracker and docs/34-critical-path.md; no GA certification'})
# Preserve generated lockfiles alongside the evidence without implying approval.
foreach($name in @('Cargo.lock','apps/desktop/package-lock.json','apps/desktop/src-tauri/Cargo.lock')){
    $path=Join-Path $root $name
    if(Test-Path -LiteralPath $path -PathType Leaf){
        $copy=($name -replace '[/\\]','-')
        Copy-Item -LiteralPath $path -Destination (Join-Path $evidence $copy)
    }
}
$results | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 (Join-Path $evidence 'results.json')
& python $evidenceTool seal --evidence $evidence
if($LASTEXITCODE -ne 0){throw 'Native evidence could not be sealed; inspect logs and rerun'}
if($ReleaseEvidence){
    & python $evidenceTool check --evidence $evidence
    if($LASTEXITCODE -ne 0){throw 'Release automation evidence is incomplete or inconsistent'}
}
$results | Format-Table gate,status,exit_code -AutoSize
Write-Output "Evidence: $evidence. Passing automation does not close GA gates automatically."
if($results | Where-Object status -eq 'FAIL_OR_BLOCKED'){exit 1}
