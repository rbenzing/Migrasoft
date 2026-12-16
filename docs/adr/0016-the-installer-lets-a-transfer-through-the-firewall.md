# ADR-0016: The installer lets a direct transfer through Windows Firewall

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-16 |
| Decided by | The owner, after testing on real PCs |

## Context

The owner tried a direct transfer between two real PCs on the same Wi-Fi, typing the new PC's address on the old one. It did not connect. The message it showed was not recorded.

The first time a program listens, Windows asks whether to allow it, and the answer it suggests covers private networks only. Windows calls many Wi-Fi networks public, and a person who accepts the suggestion, or dismisses the question, leaves a rule that blocks the transfer there. Nothing in the app can change that afterwards without administrator rights.

The old PC also accepted only private address ranges, and the new PC listed only those. Some offices give their Wi-Fi other ranges.

## Decision

- The installer, which already runs with administrator rights, removes any firewall rules for the Migrasoft program, including blocking ones, and allows it inbound on port 47474, TCP and UDP, on every kind of network. It allows only addresses on the PC's own networks and the private and cable-link ranges the app accepts. The uninstaller removes the rules.
- The app also accepts an address on any network the PC is on, whatever its range.
- The old PC tries three times before it gives up on a PC that does not answer. It says what to check, and says at once when nothing is waiting at the address.

## Consequences

- An installed Migrasoft can be reached on a network Windows calls public, without a question the person may answer wrongly.
- The rule allows only Migrasoft's own port, from nearby addresses; the code still decides who may send.
- A copy of the program that was not installed, such as a development build, still gets Windows' question.
- A network that keeps its devices from reaching each other, as many guest and office Wi-Fi networks do, still cannot carry a transfer. The message says so and suggests a cable or a drive.
- Whether this fixes what the owner saw is not known until it is tried again on the same two PCs.
