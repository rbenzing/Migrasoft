//! In-process authorization state for future snapshot broker integration.
//! Not a privilege boundary: observations must come from trusted native handles.
use crate::snapshot_plan::Preview;
use std::{
    io,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Caller {
    pub sid: String,
    pub session: u32,
    pub process: u32,
}

/// Non-cloneable, process-local, single outstanding approval. No serialized bearer token.
pub(crate) struct Pending {
    caller: Caller,
    plan: Preview,
    challenge: [u8; 32],
    scope: [u8; 32],
    issued: Instant,
}

const DECISION_BYTES: usize = 72;
const DECISION_HEADER: [u8; 8] = *b"MSV1\x01\x02\0\0";

fn scope_digest(caller: &Caller, plan: &Preview, observations: [u8; 32]) -> io::Result<[u8; 32]> {
    // Fixed field order, length-delimited by the structured format.
    let fields = serde_json::to_vec(&(
        &caller.sid,
        caller.session,
        caller.process,
        plan,
        observations,
    ))
    .map_err(|_| io::Error::other("Snapshot approval scope serialization failed"))?;
    Ok(
        *blake3::Hasher::new_derive_key("Migrasoft VSS laboratory approval scope v1")
            .update(&fields)
            .finalize()
            .as_bytes(),
    )
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Snapshot approval invalid, expired or changed",
    )
}
impl Pending {
    pub(crate) fn issue(caller: Caller, plan: Preview, observations: [u8; 32]) -> io::Result<Self> {
        if !plan.candidate
            || caller.process == 0
            || caller.session == 0
            || !caller.sid.starts_with("S-1-")
            || caller.sid.len() > 184
            || !caller.sid[2..]
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-')
        {
            return Err(denied());
        }
        let challenge = crate::crypto::random()
            .map_err(|_| io::Error::other("Snapshot challenge randomness unavailable"))?;
        let scope = scope_digest(&caller, &plan, observations)?;
        Ok(Self {
            caller,
            plan,
            challenge,
            scope,
            issued: Instant::now(),
        })
    }
    pub(crate) fn challenge(&self) -> [u8; 32] {
        self.challenge
    }
    #[cfg(all(test, windows))]
    pub(crate) fn plan(&self) -> &Preview {
        &self.plan
    }
    fn decision(&self, approved: bool) -> [u8; DECISION_BYTES] {
        let mut frame = [0; DECISION_BYTES];
        frame[..8].copy_from_slice(&DECISION_HEADER);
        frame[6] = u8::from(approved);
        frame[8..40].copy_from_slice(&self.challenge);
        frame[40..].copy_from_slice(&self.scope);
        frame
    }

    fn require_affirmative_decision(&self, frame: &[u8]) -> io::Result<()> {
        // Exact-match the only valid affirmative frame. This checks size,
        // version, operation, direction, reserved byte, challenge and scope.
        if !bool::from(self.decision(true).as_slice().ct_eq(frame)) {
            return Err(denied());
        }
        Ok(())
    }

    /// Consumes the pending state even on refusal. Must not be retried with stale observations.
    /// A successful check is not permission to elevate or access a snapshot.
    pub(crate) fn consume(
        self,
        caller: &Caller,
        observed: &Preview,
        approved: bool,
        challenge: &[u8; 32],
    ) -> io::Result<Preview> {
        self.consume_at(caller, observed, approved, challenge, Instant::now())
    }
    fn consume_at(
        self,
        caller: &Caller,
        observed: &Preview,
        approved: bool,
        challenge: &[u8; 32],
        now: Instant,
    ) -> io::Result<Preview> {
        self.validate_at(caller, observed, approved, challenge, now)?;
        Ok(self.plan)
    }
    fn validate_at(
        &self,
        caller: &Caller,
        observed: &Preview,
        approved: bool,
        challenge: &[u8; 32],
        now: Instant,
    ) -> io::Result<()> {
        if !approved
            || !observed.candidate
            || &self.caller != caller
            || &self.plan != observed
            || !bool::from(self.challenge.ct_eq(challenge))
            || !matches!(now.checked_duration_since(self.issued), Some(age) if age < Duration::from_secs(120))
        {
            return Err(denied());
        }
        Ok(())
    }
}
#[cfg(test)]
fn review_text(plan: &Preview, entries: usize) -> io::Result<String> {
    // Escape non-ASCII and control characters so a path cannot add or visually
    // reorder dialog fields. Escaped paths are quoted and never truncated.
    let source = plan.source.path.escape_default();
    let destination = plan.destination.path.escape_default();
    let text = format!(
        concat!(
            "Synthetic VSS approval lab\n\n",
            "Source: \"{}\"\nExisting repository: \"{}\"\nObserved source entries: {}\n\n",
            "Allow the lab to recheck these paths and temporarily acquire the repository writer lock?\n",
            "No shadow copy or backup will be created."
        ),
        source, destination, entries,
    );
    if text.len() > 2048 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Snapshot lab paths exceed the dialog display limit",
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot_plan::Location;
    fn sample() -> (Caller, Preview) {
        let source = Location {
            path: r"C:\Data".into(),
            volume: "a".into(),
            relative: "Data".into(),
            filesystem: "NTFS".into(),
            serial: 1,
            file_index: "4".into(),
            drive_type: 3,
        };
        let mut destination = source.clone();
        destination.path = r"D:\Backup".into();
        destination.volume = "b".into();
        destination.serial = 2;
        (
            Caller {
                sid: "S-1-5-21-1".into(),
                session: 1,
                process: 42,
            },
            Preview {
                source,
                destination,
                candidate: true,
                note: "test",
            },
        )
    }
    #[test]
    fn exact_approval() {
        let (c, p) = sample();
        let a = Pending::issue(c.clone(), p.clone(), [0; 32]).unwrap();
        let n = a.challenge();
        assert_eq!(a.consume(&c, &p, true, &n).unwrap(), p);
    }
    #[test]
    fn changed_identity_or_plan() {
        let (c, p) = sample();
        let a = Pending::issue(c.clone(), p.clone(), [0; 32]).unwrap();
        let n = a.challenge();
        let mut q = p.clone();
        q.source.file_index = "5".into();
        assert!(a.consume(&c, &q, true, &n).is_err());
        let a = Pending::issue(c.clone(), p.clone(), [0; 32]).unwrap();
        let n = a.challenge();
        let mut d = c;
        d.process += 1;
        assert!(a.consume(&d, &p, true, &n).is_err());
    }
    #[test]
    fn denial_and_expiration() {
        let (c, p) = sample();
        let a = Pending::issue(c.clone(), p.clone(), [0; 32]).unwrap();
        let n = a.challenge();
        assert!(a.consume(&c, &p, false, &n).is_err());
        let a = Pending::issue(c.clone(), p.clone(), [0; 32]).unwrap();
        let n = a.challenge();
        let expiry = a.issued + Duration::from_secs(120);
        assert!(a.consume_at(&c, &p, true, &n, expiry).is_err());
    }
    #[test]
    fn wrong_challenge() {
        let (c, p) = sample();
        let a = Pending::issue(c.clone(), p.clone(), [0; 32]).unwrap();
        let mut n = a.challenge();
        n[0] ^= 1;
        assert!(a.consume(&c, &p, true, &n).is_err());
    }
    #[test]
    fn decision_requires_exact_length_header_challenge_and_scope() {
        let (caller, plan) = sample();
        let pending = Pending::issue(caller, plan, [3; 32]).unwrap();
        let valid = pending.decision(true);
        assert!(pending.require_affirmative_decision(&valid).is_ok());
        assert!(
            pending
                .require_affirmative_decision(&pending.decision(false))
                .is_err()
        );
        assert!(pending.require_affirmative_decision(&valid[..71]).is_err());
        assert!(
            pending
                .require_affirmative_decision(&[valid.as_slice(), &[0]].concat())
                .is_err()
        );
        for index in 0..DECISION_BYTES {
            let mut altered = valid;
            altered[index] ^= 1;
            assert!(pending.require_affirmative_decision(&altered).is_err());
        }
    }

    #[test]
    fn same_challenge_cannot_transfer_to_changed_observations() {
        let (caller, plan) = sample();
        let first = Pending::issue(caller.clone(), plan.clone(), [3; 32]).unwrap();
        let mut other = Pending::issue(caller.clone(), plan.clone(), [4; 32]).unwrap();
        other.challenge = first.challenge();
        assert!(
            other
                .require_affirmative_decision(&first.decision(true))
                .is_err()
        );
        let mut changed_plan = plan;
        changed_plan.destination.file_index = "changed".into();
        let mut other = Pending::issue(caller, changed_plan, [3; 32]).unwrap();
        other.challenge = first.challenge();
        assert!(
            other
                .require_affirmative_decision(&first.decision(true))
                .is_err()
        );
    }

    #[test]
    fn review_text_escapes_controls_and_refuses_truncation() {
        let (_, mut plan) = sample();
        plan.source.path = "C:\\Source\n\u{202e}".into();
        let text = review_text(&plan, 3).unwrap();
        assert!(text.contains(r"C:\\Source\n\u{202e}"));
        assert!(!text.contains('\u{202e}'));
        assert!(text.contains("Observed source entries: 3"));
        plan.destination.path = "a".repeat(2049);
        assert!(review_text(&plan, 3).is_err());
    }
}

// Disposable native composition. Never grants the worker access to the source.
#[cfg(all(windows, any(test, feature = "vss-broker-transport-lab")))]
mod guarded {
    use super::*;
    use crate::snapshot_source::SourceCensus;
    use crate::{
        repository::snapshot_binding::{SnapshotRepositoryBinding, SnapshotWriterLease},
        snapshot_plan::GuardedPlan,
    };
    #[cfg(test)]
    use std::path::Path;

    struct GuardedApproval {
        pending: Pending,
        guards: GuardedPlan,
        repository: SnapshotRepositoryBinding,
        source_access: SourceCensus,
    }
    fn current_caller() -> io::Result<Caller> {
        let identity = migrasoft_winfs::current_identity()?;
        let token = migrasoft_winfs::inspect_current_token()?;
        if identity.elevated || token.elevated {
            return Err(denied());
        }
        Ok(Caller {
            sid: identity.sid,
            session: token.session_id,
            process: std::process::id(),
        })
    }
    impl GuardedApproval {
        fn issue(
            source: &str,
            destination: &str,
            secret: &[u8],
            recovery: bool,
        ) -> io::Result<Self> {
            let caller = current_caller()?;
            let guards = GuardedPlan::open(source, destination)?;
            let plan = guards.observe()?;
            if !plan.candidate {
                return Err(denied());
            }
            let source_access = guards.observe_source_access()?;
            let repository =
                SnapshotRepositoryBinding::authenticate(&plan.destination, secret, recovery)?;
            repository.verify_at(&plan.destination)?;
            if guards.observe()? != plan || current_caller()? != caller {
                return Err(denied());
            }
            let entries: Vec<_> = source_access
                .iter()
                .map(|(path, entry)| {
                    (
                        path,
                        entry.volume_serial,
                        entry.file_index,
                        entry.links,
                        entry.attributes,
                    )
                })
                .collect();
            let observations = serde_json::to_vec(&(repository.approval_identity(), entries))
                .map_err(|_| io::Error::other("Snapshot observations serialization failed"))?;
            let pending = Pending::issue(caller, plan, *blake3::hash(&observations).as_bytes())?;
            Ok(Self {
                pending,
                guards,
                repository,
                source_access,
            })
        }

        #[cfg(test)]
        fn review_in_windows(
            self,
        ) -> io::Result<(SnapshotWriterLease, GuardedPlan, SnapshotRepositoryBinding)> {
            let plan = self.guards.observe()?;
            let challenge = self.pending.challenge();
            self.pending.validate_at(
                &current_caller()?,
                &plan,
                true,
                &challenge,
                Instant::now(),
            )?;
            let text = review_text(self.pending.plan(), self.source_access.len())?;
            let approved =
                migrasoft_winfs::broker::confirm_lab_review("Migrasoft VSS lab review", &text)?;
            let frame = self.pending.decision(approved);
            self.consume_decision(&frame)
        }

        #[cfg(feature = "vss-broker-transport-lab")]
        fn review_with_broker(
            self,
            shadow: bool,
            publish_to: Option<&crate::repository::Repository>,
        ) -> io::Result<bool> {
            use crate::repository::VssFixturePayload;
            use migrasoft_winfs::{
                ReviewFileId, ReviewPaths,
                broker::{diagnostic_path_review, diagnostic_shadow_capture},
            };
            let plan = self.guards.observe()?;
            let challenge = self.pending.challenge();
            self.pending.validate_at(
                &current_caller()?,
                &plan,
                true,
                &challenge,
                Instant::now(),
            )?;
            let file = self
                .source_access
                .get(&["fixture.txt".to_owned()][..])
                .ok_or_else(denied)?;
            let id = |location: &crate::snapshot_plan::Location| {
                let file_index = location.file_index.parse().map_err(|_| denied())?;
                Ok::<_, io::Error>(ReviewFileId {
                    volume_serial: location.serial,
                    file_index,
                })
            };
            let file_identity = ReviewFileId {
                volume_serial: file.volume_serial,
                file_index: file.file_index,
            };
            let paths = ReviewPaths::new(
                &plan.source.path,
                &plan.destination.path,
                self.source_access.len(),
                [id(&plan.source)?, file_identity, id(&plan.destination)?],
            )?;
            let mut binding = [0; 64];
            binding[..32].copy_from_slice(&challenge);
            binding[32..].copy_from_slice(&self.pending.scope);
            let instance: [u8; 16] = crate::crypto::random()
                .map_err(|_| io::Error::other("Snapshot review pipe randomness unavailable"))?;
            let instance = hex::encode(instance);
            let decision = self.pending.decision(true);
            if let Some(repository) = publish_to {
                let Some(bytes) = diagnostic_shadow_capture(&instance, &binding, &paths)? else {
                    return Ok(false);
                };
                let payload = VssFixturePayload::read_frame(&mut bytes.as_slice())?;
                let (writer, guards, target) = self.consume_decision(&decision)?;
                let report = writer.publish_fixture(repository, &payload)?;
                drop((writer, guards, target));
                let summary = repository.verify(&report.generation.id)?;
                if summary.files != 2 || summary.directories != 1 {
                    return Err(denied());
                }
            } else {
                let (_, approved) = diagnostic_path_review(&instance, &binding, &paths, shadow)?;
                if !approved {
                    return Ok(false);
                }
                drop(self.consume_decision(&decision)?);
            }
            Ok(true)
        }

        fn consume_decision(
            self,
            frame: &[u8],
        ) -> io::Result<(SnapshotWriterLease, GuardedPlan, SnapshotRepositoryBinding)> {
            self.pending.require_affirmative_decision(frame)?;
            let challenge = self.pending.challenge();
            self.consume(true, &challenge)
        }

        // Keep the writer lease and the directory and repository handles together.
        fn consume(
            self,
            approved: bool,
            challenge: &[u8; 32],
        ) -> io::Result<(SnapshotWriterLease, GuardedPlan, SnapshotRepositoryBinding)> {
            let Self {
                pending,
                guards,
                repository,
                source_access,
            } = self;
            if !approved {
                return Err(denied());
            }
            let plan = guards.observe()?;
            repository.verify_at(&plan.destination)?;
            if guards.observe()? != plan {
                return Err(denied());
            }
            pending.validate_at(
                &current_caller()?,
                &plan,
                approved,
                challenge,
                Instant::now(),
            )?;
            if guards.observe_source_access()? != source_access {
                return Err(denied());
            }
            pending.validate_at(
                &current_caller()?,
                &plan,
                approved,
                challenge,
                Instant::now(),
            )?;

            let writer = SnapshotWriterLease::acquire(&plan.destination)?;
            // Recheck with the lock held, including approval freshness. A
            // refusal here drops the lock without publishing anything.
            repository.verify_at(&plan.destination)?;
            if guards.observe_source_access()? != source_access {
                return Err(denied());
            }
            let observed = guards.observe()?;
            pending.consume(&current_caller()?, &observed, approved, challenge)?;
            Ok((writer, guards, repository))
        }
    }

    #[cfg(feature = "vss-broker-transport-lab")]
    pub fn run_vss_path_review_lab(
        source_parent: &str,
        destination_parent: &str,
        shadow: bool,
    ) -> io::Result<bool> {
        run_vss_review(source_parent, destination_parent, shadow, false)
    }

    #[cfg(feature = "vss-broker-transport-lab")]
    pub fn run_vss_fixture_backup_lab(
        source_parent: &str,
        destination_parent: &str,
    ) -> io::Result<bool> {
        run_vss_review(source_parent, destination_parent, true, true)
    }

    #[cfg(feature = "vss-broker-transport-lab")]
    fn run_vss_review(
        source_parent: &str,
        destination_parent: &str,
        shadow: bool,
        publish: bool,
    ) -> io::Result<bool> {
        use crate::repository::Repository;

        // Check the selected locations and the caller before creating synthetic fixtures.
        if !GuardedPlan::open(source_parent, destination_parent)?
            .observe()?
            .candidate
        {
            return Err(denied());
        }
        let source = tempfile::Builder::new()
            .prefix("Migrasoft-Vss-Review-Source-")
            .tempdir_in(source_parent)?;
        let destination = tempfile::Builder::new()
            .prefix("Migrasoft-Vss-Review-Destination-")
            .tempdir_in(destination_parent)?;
        std::fs::write(
            source.path().join("fixture.txt"),
            b"Migrasoft disposable broker review fixture",
        )?;
        let root = destination.path().join("repo");
        let password = zeroize::Zeroizing::new(
            crate::crypto::random::<32>()
                .map_err(|_| io::Error::other("Fixture password randomness unavailable"))?,
        );
        let (repository, _) = Repository::create(&root, password.as_slice(), false)?;
        let local_path = |path: &std::path::Path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| io::Error::other("Non-Unicode lab fixture path"))
        };
        let accepted = GuardedApproval::issue(
            &local_path(source.path())?,
            &local_path(&root)?,
            password.as_slice(),
            false,
        )?
        .review_with_broker(shadow, publish.then_some(&repository))?;
        if accepted {
            if !root.join("writer.lock").is_file()
                || repository.list()?.len() != usize::from(publish)
            {
                return Err(io::Error::other(
                    "Unexpected disposable repository state after approval",
                ));
            }
        } else if root.join("writer.lock").exists()
            || std::fs::read_dir(root.join("commits"))?
                .next()
                .transpose()?
                .is_some()
        {
            return Err(io::Error::other(
                "Declined review modified the disposable repository",
            ));
        }
        drop(repository);
        source.close()?;
        destination.close()?;
        Ok(accepted)
    }

    #[test]
    #[ignore = "interactive two-volume non-elevated Windows lab; choose No and then Yes"]
    fn native_vss_dialog_review() {
        use crate::repository::Repository;
        let source_parent = std::env::var("MIGRASOFT_VSS_TEST_SOURCE").unwrap();
        let destination_parent = std::env::var("MIGRASOFT_VSS_TEST_DESTINATION").unwrap();
        let source = tempfile::tempdir_in(source_parent).unwrap();
        let destination = tempfile::tempdir_in(destination_parent).unwrap();
        let root = destination.path().join("repo");
        std::fs::write(
            source.path().join("fixture.txt"),
            b"disposable review fixture",
        )
        .unwrap();
        let password = b"disposable review fixture password";
        let (repository, _) = Repository::create(&root, password, false).unwrap();
        let issue = || {
            GuardedApproval::issue(
                source.path().to_str().unwrap(),
                root.to_str().unwrap(),
                password,
                false,
            )
        };
        println!("Choose No or Cancel in the first dialog.");
        let declined = issue().unwrap().review_in_windows();
        assert!(matches!(declined, Err(error) if error.kind() == io::ErrorKind::PermissionDenied));
        assert!(!root.join("writer.lock").exists());
        println!("Choose Yes in the second dialog.");
        let lease = issue().unwrap().review_in_windows().unwrap();
        assert!(repository.list().is_err());
        drop(lease);
        assert!(repository.list().unwrap().is_empty());
        source.close().unwrap();
        destination.close().unwrap();
    }

    #[test]
    #[ignore = "requires two separate local NTFS volumes and a non-elevated Windows session"]
    fn native_guarded_approval() {
        use crate::repository::Repository;
        let source_parent = std::env::var("MIGRASOFT_VSS_TEST_SOURCE").unwrap();
        let source_fixture = tempfile::tempdir_in(source_parent).unwrap();
        let source = source_fixture.path().to_str().unwrap();
        let original = source_fixture.path().join("original.txt");
        std::fs::write(&original, b"disposable access fixture").unwrap();
        let parent = std::env::var("MIGRASOFT_VSS_TEST_DESTINATION").unwrap();
        let temp = tempfile::tempdir_in(parent).unwrap();
        let dest = temp.path().join("repo");
        let lookalike = temp.path().join("lookalike");
        let password = b"snapshot approval test password";
        let (repo, _) = Repository::create(&dest, password, false).unwrap();
        std::fs::create_dir_all(lookalike.join("objects")).unwrap();
        std::fs::create_dir(lookalike.join("commits")).unwrap();
        std::fs::copy(dest.join("repo.header"), lookalike.join("repo.header")).unwrap();
        let dest = dest.to_str().unwrap();
        assert!(GuardedApproval::issue(source, dest, b"incorrect test password", false).is_err());
        let lock = Path::new(dest).join("writer.lock");
        let rejected = GuardedApproval::issue(source, dest, password, false).unwrap();
        let mut wrong = rejected.pending.challenge();
        wrong[0] ^= 1;
        assert!(rejected.consume(true, &wrong).is_err());
        assert!(!lock.exists());

        let rejected = GuardedApproval::issue(source, dest, password, false).unwrap();
        let mut wrong_scope = rejected.pending.decision(true);
        wrong_scope[40] ^= 1;
        assert!(rejected.consume_decision(&wrong_scope).is_err());
        assert!(!lock.exists());

        let changed = GuardedApproval::issue(source, dest, password, false).unwrap();
        let challenge = changed.pending.challenge();
        let added = source_fixture.path().join("added.txt");
        std::fs::write(&added, b"not in the original census").unwrap();
        assert!(changed.consume(true, &challenge).is_err());
        assert!(!lock.exists());
        std::fs::remove_file(added).unwrap();

        let pending = GuardedApproval::issue(source, dest, password, false).unwrap();
        let plan = pending.pending.plan().clone();
        let challenge = pending.pending.challenge();
        let (writer, guards, repository) = pending.consume(true, &challenge).unwrap();
        assert!(lock.is_file());
        assert!(repo.list().is_err());
        let contender = GuardedApproval::issue(source, dest, password, false).unwrap();
        let contender_challenge = contender.pending.challenge();
        assert!(contender.consume(true, &contender_challenge).is_err());
        assert_eq!(guards.observe().unwrap(), plan);
        repository.verify_at(&plan.destination).unwrap();
        let lookalike = GuardedPlan::open(source, lookalike.to_str().unwrap())
            .unwrap()
            .observe()
            .unwrap();
        assert!(repository.verify_at(&lookalike.destination).is_err());
        for name in ["objects", "commits"] {
            let original = Path::new(dest).join(name);
            let moved = Path::new(dest).join(format!("{name}-moved"));
            assert!(std::fs::rename(&original, &moved).is_err());
            assert!(original.is_dir());
            assert!(!moved.exists());
        }
        drop((writer, guards, repository));
        assert!(repo.list().unwrap().is_empty());
        let objects = Path::new(dest).join("objects");
        let moved = Path::new(dest).join("objects-moved");
        std::fs::rename(&objects, &moved).unwrap();
        assert!(GuardedApproval::issue(source, dest, password, false).is_err());
        std::fs::rename(moved, objects).unwrap();
        let pending = GuardedApproval::issue(source, dest, password, false).unwrap();
        let challenge = pending.pending.challenge();
        assert!(pending.consume(false, &challenge).is_err());
        temp.close().unwrap();
        source_fixture.close().unwrap();
    }
}

#[cfg(all(windows, feature = "vss-broker-transport-lab"))]
pub use guarded::{run_vss_fixture_backup_lab, run_vss_path_review_lab};
