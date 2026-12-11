# Snapshot authorization contract (0.10.24)

The test-only Rust module `snapshot_authorization` models a single pending snapshot approval. It keeps the original caller SID, session, process and complete source/destination preview in memory, issues a random 256-bit challenge, and consumes its non-cloneable state on any attempt. The caller and observations must match exactly, approval must be affirmative, the challenge must match and monotonic age must be under 120 seconds. The implementation is deliberately not compiled into normal builds.

## Remaining production boundary

The existing UAC diagnostic protocol is unchanged. Neither the challenge nor a successful state check proves user consent or grants access. Caller fields and directory observations are inputs to a model, not OS-authenticated claims. Production work must authenticate the pipe peer and token, pin process and directory handles, verify the actual user approval in a trusted privileged UI, restrict capture to the caller's authorized data, bind the repository identity and lifetime, and preserve those bindings through writer-aware snapshot creation, capture and cleanup. No reusable capability, elevated file read or arbitrary snapshot path has been introduced. No native compilation or Windows execution was possible.

## Acceptance

Four Rust tests are authored; seven Python checks independently exercise the state contract. Native broker integration and adversarial Windows tests remain mandatory. All GA gates remain open.
