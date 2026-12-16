# Direct transfer

Code: [transfer.rs](../../crates/migrasoft-core/src/transfer.rs). Decision: [ADR-0004](../adr/0004-pair-a-direct-transfer-with-a-code.md). Wire format: [data model](../data-model.md#direct-transfer).

## Purpose

Send a backup straight from the old PC to the new one, with no drive in between, so that only the PC showing the code can receive it.

## How it works

```mermaid
sequenceDiagram
    participant Old as Old PC
    participant New as New PC
    Note over New: listens on port 47474 and shows an 8-digit code
    Old->>New: is anyone waiting? (broadcast, once per network adapter)
    New-->>Old: name and port
    Note over Old: the person types the code
    Old->>New: SPAKE2 message
    New-->>Old: SPAKE2 message
    Old->>New: proof of the key
    New-->>Old: proof of the key, or "wrong code"
    Old->>New: description and documents
    Note over New: the person chooses what to put back
    Old->>New: the rest of the backup, sealed with the key
    New-->>Old: receipt made from the key
```

1. **The new PC waits.** Restore has "Receive from another PC". It shows the code and this PC's addresses.
2. **The old PC finds it.** It asks on every connected adapter, so that a cable link is covered as well as the Wi-Fi. If none answers, an address can be typed. A PC that does not answer is tried three times, five seconds each, with a second between; the person can stop it meanwhile.
3. **They agree on a key.** Both run SPAKE2 with the code. Each then proves it holds the key before any data moves.
4. **The backup arrives.** It is the same stream as on a drive, sealed under the agreed key. The new PC shows the same "what should be put back" screen as for a drive, from the description at the start of the stream. The old PC's progress pauses while the person chooses.
5. **The new PC restores as it reads,** so it needs no room for a second copy.
6. **The receipt.** When the new PC has read everything it sends a receipt made from the key. Only then does the old PC say that everything was sent.

## What it refuses

- **A wrong code.** It uses one of three tries. After the third the new PC stops listening and a new code is needed.
- **Something else connecting to the port.** It is ignored and uses no try. Each connection has ten seconds in all to show that it knows the code.
- **A PC that answers without knowing the code.** It is sent nothing.
- **An address that is not nearby.** Only the ranges that private networks and direct cable links use, addresses on a network this PC is on, and the same PC are accepted, in both directions. The public internet is kept out by address; who may receive is decided by the code.

## When something fails

| What happens | What the person is left with |
|---|---|
| The connection drops | The files already restored stay on the new PC. Start again on both PCs |
| The person cancels on either PC | It takes effect at once, also while one PC waits for the other |
| The new PC cannot listen | It says so. Usually another program has the port |
| Nothing is waiting at the typed address | The old PC says so at once, and how to start the new PC waiting |
| The new PC does not answer | After three tries, the old PC says what to check: the code still showing, the same network, and Wi-Fi that keeps devices apart, for which a cable or a drive is the way |
| The old PC takes minutes to count a large profile | The new PC waits for as long as the person does |
| The old PC goes silent mid-transfer | The new PC gives up after two minutes |

## Limits

- **Has not yet worked between two real PCs.** The owner's first try, on the same Wi-Fi, did not connect; the changes in [ADR-0016](../adr/0016-the-installer-lets-a-transfer-through-the-firewall.md) followed and have not been tried there yet. See the [readiness review](../prr.md).
- No resume: a transfer that stops starts again from the beginning.
- The installer allows Migrasoft through Windows Firewall on port 47474, TCP and UDP, on every kind of network, from nearby addresses only, and the uninstaller removes the rules ([ADR-0016](../adr/0016-the-installer-lets-a-transfer-through-the-firewall.md)). A copy that was not installed gets Windows' own question.
- A network that keeps its devices from reaching each other, as many guest and office Wi-Fi networks do, cannot carry a transfer.
- IPv4 only.
- An ordinary USB-C cable does not connect two PCs. The destination step says which cables do.

## How it is tested

Over a real local connection: a backup sent with the right code is restored and confirmed; wrong codes; three wrong codes; a client that is not Migrasoft; an impostor that does not know the code; cancelling each of the three waits; being found by name; a PC that does not answer tried three times and explained, or stopped between tries; an address where nothing waits reported at once; an address on this PC's own networks accepted whatever its range. A test holds the installer's firewall rule to the transfer's port and to the ranges the app accepts. Through the real commands: a backup arrives, is described, and is restored where chosen. The sending command is exercised only by the interface tests, because one process holds one job and cannot be both ends; two copies of the real app on one PC have been driven by script.
