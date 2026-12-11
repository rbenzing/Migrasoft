# Compression and sparse allocation in hard-link groups

Migrasoft 0.10.63 backs up complete, in-root groups of hard-linked compressed files and hard-linked sparse files. The group shares authenticated metadata. Every member must agree on logical bytes, compressed state, sparse intervals and basic metadata. Sparse interval reads allow linked files, and sparse backups still validate zero-filled holes.

Full and journaled selective recovery verify the first file's logical bytes, then set its storage layout while it has one name. The native setters validate the owned file identity before applying storage changes. Additional selected names are linked only after the first file is ready. When a recovery has a completed receipt or needs to resume, Migrasoft verifies the existing link topology, storage layout and logical bytes before accepting the outputs.

The destination must be local NTFS with the required volume capabilities. Existing bounds on sparse intervals and output size remain in effect. Files that combine compression or sparse storage with named streams still require separate support. General ACL fidelity, directory storage inheritance and live profile recovery of linked files also remain open.

The Windows integration fixtures exercise archive export and import, full and selective recovery, a single selected compressed name, and refusal of a dense replacement with the expected hard-link topology and bytes. The fixtures cross-compile. Native Windows 11 runtime evidence remains outstanding.
