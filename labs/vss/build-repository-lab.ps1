# Build only, using a trusted x64 MSVC developer shell; do NOT compile elevated.
# Copy the two resulting executables together into a trusted administrator-only
# directory before using the separate elevated disposable-VM procedure.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
& (Join-Path $PSScriptRoot 'build.ps1')
Push-Location $root
try {
    $target = Join-Path $root 'target\vss-repository-lab'
    & cargo build --locked --release -p migrasoft-core --features vss-lab --example vss_repository_lab --target x86_64-pc-windows-msvc --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw "VSS repository harness compilation failed: $LASTEXITCODE" }
    $exe = Join-Path $target 'x86_64-pc-windows-msvc\release\examples\vss_repository_lab.exe'
    Copy-Item -LiteralPath $exe -Destination (Join-Path $PSScriptRoot 'vss_repository_lab.exe') -Force
    foreach ($name in @('vss-lab.exe','vss_repository_lab.exe')) {
        $hash = Get-FileHash -LiteralPath (Join-Path $PSScriptRoot $name) -Algorithm SHA256
        Write-Output "$name SHA256 $($hash.Hash)"
    }
    Write-Output 'Build only; no snapshot executed. See docs/38-vss-repository-lab.md for isolated acceptance.'
} finally { Pop-Location }
