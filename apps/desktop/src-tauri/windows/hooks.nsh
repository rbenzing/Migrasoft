; Lets the new PC be reached by the old one for a direct transfer.
;
; The first time a program listens, Windows asks whether to allow it, and the
; answer it suggests covers only private networks. Many Wi-Fi networks are
; public to Windows, so a transfer there could never connect. The installer
; runs with administrator rights, so it allows Migrasoft itself: inbound on its
; one port, from the addresses the app accepts, on every kind of network.
;
; Rules made earlier for this program are removed first, including the ones
; Windows makes to block it when its question is turned down.

!define MIGRASOFT_NEARBY "localsubnet,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,169.254.0.0/16"

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name=all program="$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $0
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="Migrasoft direct transfer" description="Lets the old PC send its backup to this one." dir=in action=allow program="$INSTDIR\${MAINBINARYNAME}.exe" protocol=TCP localport=47474 remoteip=${MIGRASOFT_NEARBY} profile=any'
  Pop $0
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="Migrasoft finding the new PC" description="Lets the old PC find this one on the network." dir=in action=allow program="$INSTDIR\${MAINBINARYNAME}.exe" protocol=UDP localport=47474 remoteip=${MIGRASOFT_NEARBY} profile=any'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name=all program="$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $0
!macroend
