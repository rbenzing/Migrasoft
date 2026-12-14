//! Opt-in transport smoke executable for a disposable Windows VM.
#[cfg(all(windows, feature = "vss-broker-transport-lab"))]
mod lab {
    use migrasoft_winfs::broker::{
        confirm_lab_review, diagnostic_scope_echo, diagnostic_scope_review, worker_path_review,
        worker_scope_echo, worker_scope_review, worker_shadow_capture,
    };
    use std::io;

    fn review_scope() -> blake3::Hash {
        blake3::hash(b"Migrasoft synthetic scope review lab v1")
    }

    fn synthetic_review(binding: &[u8; 64]) -> io::Result<bool> {
        if &binding[32..] != review_scope().as_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Unexpected synthetic review scope",
            ));
        }
        confirm_lab_review(
            "Migrasoft elevated transport lab",
            "Return Yes for this fixed synthetic transport review? No files or shadow copies will be accessed.",
        )
    }

    pub fn run() -> io::Result<()> {
        let mut args = std::env::args().skip(1);
        match (
            args.next().as_deref(),
            args.next(),
            args.next(),
            args.next(),
        ) {
            (Some("--run-shadow-backup"), Some(source), Some(destination), None) => {
                if migrasoft_core::run_vss_fixture_backup_lab(&source, &destination)? {
                    println!(
                        "The verified shadow fixture was committed and verified in the disposable repository. Lab cleanup completed."
                    );
                } else {
                    println!("Shadow backup declined. No generation was published.");
                }
                Ok(())
            }
            (Some("--internal-broker-shadow-capture"), Some(id), Some(pid), None) => {
                let pid = pid
                    .parse::<u32>()
                    .map_err(|_| io::Error::other("Invalid caller process ID"))?;
                worker_shadow_capture(&id, pid)
            }
            (
                Some(mode @ ("--run-path-review" | "--run-shadow-access")),
                Some(source),
                Some(destination),
                None,
            ) => {
                let shadow = mode == "--run-shadow-access";
                let approved =
                    migrasoft_core::run_vss_path_review_lab(&source, &destination, shadow)?;
                if approved && shadow {
                    println!(
                        "The pinned requester token read the synthetic VSS shadow. The requester reported cleanup."
                    );
                } else if approved {
                    println!(
                        "Path review accepted. The worker and caller rechecked the fixture and released its writer lock."
                    );
                } else {
                    println!("Path review declined. No writer lock was acquired.");
                }
                Ok(())
            }
            (
                Some(mode @ ("--internal-broker-path-check" | "--internal-broker-shadow-check")),
                Some(id),
                Some(pid),
                None,
            ) => {
                let pid = pid
                    .parse::<u32>()
                    .map_err(|_| io::Error::other("Invalid caller process ID"))?;
                worker_path_review(&id, pid, mode == "--internal-broker-shadow-check")
            }
            (
                Some(mode @ ("--internal-broker-scope-echo" | "--internal-broker-scope-review")),
                Some(id),
                Some(pid),
                None,
            ) => {
                let pid = pid
                    .parse::<u32>()
                    .map_err(|_| io::Error::other("Invalid caller process ID"))?;
                if mode == "--internal-broker-scope-review" {
                    worker_scope_review(&id, pid, synthetic_review)
                } else {
                    worker_scope_echo(&id, pid)
                }
            }
            (Some(mode @ ("--run-scope-echo" | "--run-scope-review")), None, None, None) => {
                let mut instance = [0; 16];
                let mut binding = [0; 64];
                getrandom::fill(&mut instance)
                    .map_err(|_| io::Error::other("Pipe ID randomness unavailable"))?;
                getrandom::fill(&mut binding[..32])
                    .map_err(|_| io::Error::other("Challenge randomness unavailable"))?;
                let id = hex::encode(instance);
                if mode == "--run-scope-review" {
                    binding[32..].copy_from_slice(review_scope().as_bytes());
                    let (report, approved) = diagnostic_scope_review(&id, &binding)?;
                    let decision = if approved { "Yes" } else { "No" };
                    println!(
                        "Synthetic scope review returned {decision} from worker {} in session {}.",
                        report.worker_pid, report.session_id
                    );
                } else {
                    binding[32..].copy_from_slice(
                        blake3::hash(b"Migrasoft synthetic scope echo lab").as_bytes(),
                    );
                    let report = diagnostic_scope_echo(&id, &binding)?;
                    println!(
                        "Synthetic scope echo matched for worker {} in session {}.",
                        report.worker_pid, report.session_id
                    );
                }
                Ok(())
            }
            _ => Err(io::Error::other(
                "Run the disposable Windows lab with --run-scope-echo, --run-scope-review, --run-path-review, --run-shadow-access, or --run-shadow-backup SOURCE_PARENT REPOSITORY_PARENT",
            )),
        }
    }
}

#[cfg(all(windows, feature = "vss-broker-transport-lab"))]
fn main() -> std::io::Result<()> {
    lab::run()
}

#[cfg(not(all(windows, feature = "vss-broker-transport-lab")))]
fn main() -> std::io::Result<()> {
    Err(std::io::Error::other(
        "Windows and opt-in vss-broker-transport-lab feature required",
    ))
}
