# Run locally in 64-bit Windows PowerShell 5.1, elevated. No password arguments.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Name,
      [Parameter(Mandatory=$true)][string]$SourceSid,
      [switch]$Apply)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess -or $PSVersionTable.PSEdition -ne 'Desktop') { throw '64-bit Windows PowerShell required' }
if ($Name -cnotmatch '\A[A-Za-z][A-Za-z0-9_-]{0,19}\z' -or $Name -match '\A(?:Administrator|Guest|DefaultAccount|WDAGUtilityAccount|SYSTEM|CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])\z') { throw 'Unsupported account name' }
if ($SourceSid -cnotmatch '\AS-1-5-21-(0|[1-9][0-9]{0,9})-(0|[1-9][0-9]{0,9})-(0|[1-9][0-9]{0,9})-([1-9][0-9]{3,9})\z') { throw 'Canonical source account SID required' }
foreach ($part in ($SourceSid.Substring(9).Split('-'))) { $n = [uint32]0; if (-not [uint32]::TryParse($part,[ref]$n)) { throw 'SID component outside range' } }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Local elevated administrator required' }
Import-Module (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.LocalAccounts\Microsoft.PowerShell.LocalAccounts.psd1') -ErrorAction Stop
function Assert-UnusedName {
    if (@(Microsoft.PowerShell.LocalAccounts\Get-LocalUser | Where-Object { $_.Name -ieq $Name }).Count -ne 0) { throw 'Account already exists; use existing-profile workflow instead' }
    if (@(Microsoft.PowerShell.LocalAccounts\Get-LocalGroup | Where-Object { $_.Name -ieq $Name }).Count -ne 0) { throw 'Name conflicts with local group' }
}
$usersSid = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-545')
$users = Microsoft.PowerShell.LocalAccounts\Get-LocalGroup -SID $usersSid
Assert-UnusedName
[pscustomobject]@{ SourceSid=$SourceSid; ProposedLocalName=$Name; DestinationComputer=$env:COMPUTERNAME; AccountType='Standard local user'; Mode= $(if ($Apply) {'Apply'} else {'Preview'}); ProfileInitialization='Interactive Windows sign-in required' } | Out-Host
if (-not $Apply) { return }
if ((Read-Host 'Type the exact proposed account name to authorize creation') -cne $Name) { throw 'Approval mismatch' }
$password = Read-Host 'Enter a NEW destination password (not the source password)' -AsSecureString
try {
    if ($password.Length -eq 0) { throw 'Empty password refused' }
    Assert-UnusedName
    # Create disabled; never enable until explicit local group verification succeeds.
    $created = Microsoft.PowerShell.LocalAccounts\New-LocalUser -Name $Name -Password $password -Disabled -Description 'Migrasoft destination profile'
    $sid = $created.SID
    try {
        if ($sid.Value -eq $SourceSid -or $sid.Value -cnotmatch '\AS-1-5-21-[0-9]+-[0-9]+-[0-9]+-[0-9]+\z') { throw 'Unexpected destination SID' }
        $members = @(Microsoft.PowerShell.LocalAccounts\Get-LocalGroupMember -SID $usersSid)
        if (-not ($members | Where-Object { $_.SID.Value -eq $sid.Value })) { Microsoft.PowerShell.LocalAccounts\Add-LocalGroupMember -SID $usersSid -Member $created }
        # Refuse any direct local group other than Users, including Administrators.
        foreach ($group in Microsoft.PowerShell.LocalAccounts\Get-LocalGroup) {
            $matches = @(Microsoft.PowerShell.LocalAccounts\Get-LocalGroupMember -SID $group.SID | Where-Object { $_.SID.Value -eq $sid.Value })
            if ($matches.Count -gt 0 -and $group.SID.Value -ne $usersSid.Value) { throw 'Unexpected local group membership' }
        }
        $verified = Microsoft.PowerShell.LocalAccounts\Get-LocalUser -SID $sid
        if ($verified.Name -cne $Name -or $verified.Enabled) { throw 'Account changed during provisioning' }
        Microsoft.PowerShell.LocalAccounts\Enable-LocalUser -SID $sid
        $verified = Microsoft.PowerShell.LocalAccounts\Get-LocalUser -SID $sid
        if (-not $verified.Enabled -or $verified.Name -cne $Name) { throw 'Account enable readback failed' }
        [pscustomobject]@{ SourceSid=$SourceSid; DestinationSid=$sid.Value; DestinationName=$Name; DestinationComputer=$env:COMPUTERNAME; ProfileInitialized=$false; Next='Sign in to the new account, launch Migrasoft non-elevated, verify SID and approve the personal merge.' }
    } catch {
        # Never delete an account or existing profile automatically.
        try { Microsoft.PowerShell.LocalAccounts\Disable-LocalUser -SID $sid } catch { Write-Warning 'Could not disable newly created account; administrator inspection required' }
        throw
    }
} finally { $password.Dispose() }
