//! In-memory restoration ordering contract. No actual OS mutations or durable journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Planned,
    Approved,
    Staged,
    Checkpointed,
    Applying,
    Verified,
    Committed,
    NeedsRecovery,
    Aborted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Approve,
    StageVerified,
    CheckpointSaved,
    BeginApply,
    VerificationPassed,
    Commit,
    Interrupt,
    Abort,
}
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidTransition;
impl Stage {
    pub fn advance(self, event: Event) -> Result<Self, InvalidTransition> {
        use Event::*;
        use Stage::*;
        Ok(match (self, event) {
            (Planned, Approve) => Approved,
            (Approved, StageVerified) => Staged,
            (Staged, CheckpointSaved) => Checkpointed,
            (Checkpointed, BeginApply) => Applying,
            (Applying, VerificationPassed) => Verified,
            (Verified, Commit) => Committed,
            (Applying | Verified, Interrupt | Abort) => NeedsRecovery,
            (Planned | Approved | Staged | Checkpointed, Interrupt | Abort) => Aborted,
            _ => return Err(InvalidTransition),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn happy() {
        let mut s = Stage::Planned;
        for e in [
            Event::Approve,
            Event::StageVerified,
            Event::CheckpointSaved,
            Event::BeginApply,
            Event::VerificationPassed,
            Event::Commit,
        ] {
            s = s.advance(e).unwrap();
        }
        assert_eq!(s, Stage::Committed);
    }
    #[test]
    fn no_unapproved_apply_or_commit() {
        assert!(Stage::Planned.advance(Event::BeginApply).is_err());
        assert!(Stage::Staged.advance(Event::BeginApply).is_err());
        assert!(Stage::Applying.advance(Event::Commit).is_err());
        assert!(Stage::Committed.advance(Event::Abort).is_err());
    }
    #[test]
    fn interrupted_apply_requires_recovery() {
        assert_eq!(
            Stage::Applying.advance(Event::Interrupt),
            Ok(Stage::NeedsRecovery)
        );
        assert!(Stage::NeedsRecovery.advance(Event::BeginApply).is_err());
    }
}
