# Local reachability test, not Migrasoft transport certification. No firewall changes.
[CmdletBinding()]
param([Parameter(Mandatory)][int]$InterfaceIndex,[Parameter(Mandatory)][ipaddress]$PeerIPv4)
$ErrorActionPreference='Stop'
if($PeerIPv4.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork){throw 'IPv4 only for this probe'}
$adapter=Get-NetAdapter -InterfaceIndex $InterfaceIndex
$ip=Get-NetIPAddress -InterfaceIndex $InterfaceIndex -AddressFamily IPv4 | Where-Object AddressState -eq Preferred | Select-Object -First 1
if(-not $ip){throw 'No preferred IPv4 address on selected adapter'}
$route=Find-NetRoute -RemoteIPAddress $PeerIPv4.IPAddressToString
$selectedRoute=@($route | Where-Object { $_.CimClass.CimClassName -eq 'MSFT_NetRoute' })
if($selectedRoute.Count -ne 1 -or $selectedRoute[0].InterfaceIndex -ne $InterfaceIndex){throw 'Route is not uniquely on the selected interface; no probe sent'}
Write-Host "Selected: $($adapter.Name) / $($adapter.InterfaceDescription). Confirm this is the USB4 adapter physically."
& "$env:SystemRoot\System32\PING.EXE" -4 -n 3 $PeerIPv4.IPAddressToString
if($LASTEXITCODE -ne 0){throw 'Peer ping failed'}
