# Build only. Run from x64 Native Tools Command Prompt / Developer PowerShell.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    & cl.exe /nologo /W4 /WX /EHsc /std:c++17 /DUNICODE /D_UNICODE requester.cpp /Fe:vss-lab.exe
    if ($LASTEXITCODE -ne 0) { throw "VSS lab compilation failed: $LASTEXITCODE" }
} finally { Pop-Location }
