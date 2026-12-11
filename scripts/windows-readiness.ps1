# Read-only lab diagnostics. Does not elevate, create snapshots, change firewall, or collect credentials.
[CmdletBinding()]
param([switch]$IncludeVss)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Windows required' }
function Probe([scriptblock]$Body) {
    try { [ordered]@{ status='observed'; data=(& $Body) } }
    catch { [ordered]@{ status='unavailable'; error=$_.Exception.GetType().Name } }
}
$report = [ordered]@{
    version='0.0.3'; timestamp=[DateTime]::UtcNow.ToString('o');
    os=(Probe { Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber,OSArchitecture });
    architecture=$env:PROCESSOR_ARCHITECTURE; is64BitOS=[Environment]::Is64BitOperatingSystem;
    elevated=([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator);
    volumes=(Probe { Get-Volume | Select-Object DriveLetter,FileSystemType,HealthStatus,Size,SizeRemaining });
    adapters=(Probe { Get-NetAdapter | Select-Object Name,InterfaceDescription,InterfaceIndex,Status,LinkSpeed });
    usb4Candidates=(Probe { Get-PnpDevice -PresentOnly | Where-Object { $_.FriendlyName -match 'USB4|Thunderbolt' } | Select-Object FriendlyName,Status });
    webview2=(Probe { $p = Join-Path ${env:ProgramFiles(x86)} 'Microsoft\EdgeWebView\Application'; if(Test-Path -LiteralPath $p){ Get-ChildItem -LiteralPath $p -Directory | Where-Object Name -match '^\d+(\.\d+){3}$' | Select-Object -ExpandProperty Name } else { 'Runtime path not detected; verify alternate installation locations' } });
}
if($IncludeVss){$report['vssWriters']=Probe { & "$env:SystemRoot\System32\vssadmin.exe" list writers; if($LASTEXITCODE -ne 0){throw 'vssadmin failed'} };$report['vssProviders']=Probe { & "$env:SystemRoot\System32\vssadmin.exe" list providers; if($LASTEXITCODE -ne 0){throw 'vssadmin failed'} }}
$report | ConvertTo-Json -Depth 7
