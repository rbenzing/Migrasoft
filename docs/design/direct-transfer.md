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
2. **The old PC finds it.** It asks on every connected adapter, so that a cable link is covered as well as the Wi-Fi. If none answers, an address can be typed.
3. **They agree on a key.** Both run SPAKE2 with the code. Each then proves it holds the key before any data moves.
4. **The backup arrives.** It is the same stream as on a drive, sealed under the agreed key. The new PC shows the same "what should be put back" screen as for a drive, from the description at the start of the stream. The old PC's progress pauses while the person chooses.
5. **The new PC restores as it reads,** so it needs no room for a second copy.
6. **The receipt.** When the new PC has read everything it sends a receipt made from the key. Only then does the old PC say that everything was sent.

## What it refuses

- **A wrong code.** It uses one of three tries. After the third the new PC stops listening and a new code is needed.
- **Something else connecting to the port.** It is ignored and uses no try. Each connection has ten seconds in all to show that it knows the code.
- **A PC that answers without knowing the code.** It is sent nothing.
- **An address that is not private.** Only the ranges that private networks and direct cable links use, and the same PC, are accepted, in both directions. The public internet is kept out by address; who may receive is decided by the code.

## When something fails

| What happens | What the person is left with |
|---|---|
| The connection drops | The files already restored stay on the new PC. Start again on both PCs |
| The person cancels on either PC | It takes effect at once, also while one PC waits for the other |
| The new PC cannot listen | It says so. Usually another program has the port, or the firewall refused |
| The old PC takes minutes to count a large profile | The new PC waits for as long as the person does |
| The old PC goes silent mid-transfer | The new PC gives up after two minutes |

## Limits

- **Not yet run between two real PCs** or over a real cable. See the [readiness review](../prr.md).
- No resume: a transfer that stops starts again from the beginning.
- Windows Firewall asks the first time the new PC listens. It has to be allowed for private networks.
- IPv4 only.
- An ordinary USB-C cable does not connect two PCs. The destination step says which cables do.

## How it is tested

Over a real local connection: a backup sent with the right code is restored and confirmed; wrong codes; three wrong codes; a client that is not Migrasoft; an impostor that does not know the code; cancelling each of the three waits; being found by name. Through the real commands: a backup arrives, is described, and is restored where chosen. The sending command is exercised only by the interface tests, because one process holds one job and cannot be both ends; two copies of the real app on one PC have been driven by script.
