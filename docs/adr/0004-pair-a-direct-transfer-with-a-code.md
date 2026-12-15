# ADR-0004: Pair a direct transfer with a short code

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner (direct transfer and the code); engineering (the protocol) |

## Context

Without a drive, the backup has to go from one PC to the other over a network or a cable. The two PCs have no account in common and no certificate. The person can see both screens.

An ordinary USB-C cable does not connect two PCs. What does is anything Windows shows as a network connection: the same Wi-Fi or Ethernet network, Thunderbolt, USB4, or a USB transfer cable with its driver.

## Decision

The new PC listens and shows an eight-digit code. The old PC connects and the person types the code there. The two run SPAKE2, a password-authenticated key exchange, so they agree on a key only if both used the same code. Each proves it holds the key before any data moves, and the backup is sealed under that key with the same stream format as on a drive.

- Three wrong codes end the wait, and a new code is needed.
- Only private addresses, direct cable links and the same PC are accepted, in both directions.
- The new PC restores from the connection as it arrives, and ends with a receipt made from the key.
- No password is asked: the code is what protects a transfer.

## Consequences

- Someone watching or relaying the connection learns nothing that lets them try codes afterwards. A guesser has three chances in a hundred million.
- The key is stored nowhere, so a recorded transfer cannot be opened later.
- The new PC needs no room for a second copy.
- A transfer that stops part-way starts again from the beginning. There is no resume.
- Windows Firewall asks the first time the new PC listens, and the app can only tell the person to allow it.
- It needs the `spake2` crate: see [ADR-0012](0012-accept-the-curve-library-advisory.md).
- The protocol is in [direct transfer](../design/direct-transfer.md).
