# VSS approval publication directories

The non-elevated lab checks the existing repository's `objects` and `commits` directories using handles with read attributes, list directory and add file access. Both directories must resolve under the expected repository path and volume. The lab retains each handle and its identity alongside the authenticated header. It reopens each directory with the original rights and checks it against the retained identity before approving the operation.

The directory opens permit concurrent writes and deny delete sharing. The check performs no publication or coordination lock acquisition. Production must still acquire the repository writer lock and revalidate the binding before publishing, then verify the resulting generation. Regular backup and desktop directory preflight follow their existing paths.

## Native acceptance

Use the two-volume disposable NTFS fixture described in `docs/62-vss-repository-binding.md` and run `cargo test -p migrasoft-core native_guarded_approval -- --ignored`. The fixture now also tries to rename both directories while they are pinned, confirms an ordinary rename is possible after release, and checks that approval fails when a publication directory is absent. Separately exercise ACLs that grant attributes but deny list or add-file access to each directory. All results are pending Windows execution.
