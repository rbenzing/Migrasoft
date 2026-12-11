# Build in a non-elevated Windows x64 MSVC developer shell.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Push-Location $PSScriptRoot
try {
    & cl.exe /nologo /LD /MT /W4 /WX /EHsc /std:c++17 /DUNICODE /D_UNICODE /DMIGRASOFT_BROKER_SHADOW_DLL requester.cpp /Fe:migrasoft_vss_broker_lab.dll
    if ($LASTEXITCODE -ne 0) { throw "VSS broker lab DLL build failed: $LASTEXITCODE" }
} finally { Pop-Location }
Push-Location $root
try {
    $target = Join-Path $root 'target\vss-broker-shadow-lab'
    & cargo build --locked --release -p migrasoft-core --features vss-broker-transport-lab --example vss_broker_transport_lab --target x86_64-pc-windows-msvc --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw "VSS broker shadow example build failed: $LASTEXITCODE" }
    $exe = Join-Path $target 'x86_64-pc-windows-msvc\release\examples\vss_broker_transport_lab.exe'
    Copy-Item -LiteralPath $exe -Destination (Join-Path $PSScriptRoot 'vss_broker_transport_lab.exe') -Force
    foreach ($name in @('vss_broker_transport_lab.exe', 'migrasoft_vss_broker_lab.dll')) {
        Get-FileHash -LiteralPath (Join-Path $PSScriptRoot $name) -Algorithm SHA256
    }
} finally { Pop-Location }
