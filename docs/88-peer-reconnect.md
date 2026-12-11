# Peer archive reconnection

The desktop creates MPA3 invitations for a specific receiver address, expected sender address, new destination and approved size limit. An interruption can trigger a new TLS connection inside the same operation. Each connection must pass the original certificate and token checks. After the first authenticated offer, the receiver pins the archive length and SHA-256 digest. Each resume verifies the complete retained prefix before appending and checks the full digest before publication.

The sender and receiver each attempt up to five connections. The sender pauses one second before retrying a recoverable network error. The receiver waits up to 30 seconds after an interrupted attempt. Existing idle and total session limits still apply. Authentication, route, protocol, integrity and disk failures end the operation. Automatic discovery and interface migration are outside this flow. A longer interruption can be resumed using a fresh invitation and the unchanged archive.

The receiver sends a receipt after publishing the final archive. If that connection breaks before acknowledgement, it can reply to a matching authenticated reconnect with the committed receipt without opening a new partial or publishing again. Receipt replay is held in memory for the active operation. If the receiver exits, the sender can still report an uncertain outcome. Check the receiver's destination in that case.

New Windows publications use the flushed no-replace move. The sender still accepts existing MPA1 and MPA2 invitations. Receivers using the older core preparation API still issue MPA2 invitations.
