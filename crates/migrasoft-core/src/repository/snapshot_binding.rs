//! Destination repository binding for non-elevated snapshot capture and approval.
use super::*;
use crate::snapshot_plan::Location;
use migrasoft_winfs::{FileIdentity, open_repository_publication_guard, volume::directory_volume};

type IdentityFields = (u32, u64, u32, u32);
pub(crate) type RepositoryApprovalIdentity = ([u8; 32], [IdentityFields; 3]);

const PUBLICATION_DIRECTORIES: [&str; 2] = ["objects", "commits"];

struct PublicationDirectory {
    handle: File,
    identity: FileIdentity,
}

impl PublicationDirectory {
    fn open(root: &Location, name: &str) -> io::Result<Self> {
        let path = Path::new(&root.path).join(name);
        let handle = open_repository_publication_guard(&path)?;
        let identity = migrasoft_winfs::inspect(&handle)?.0;
        let volume = directory_volume(&handle)?;
        let relative = format!("{}\\{name}", root.relative);
        if volume.guid_root != root.volume
            || volume.serial != root.serial
            || !volume.relative.eq_ignore_ascii_case(&relative)
        {
            return Err(bad(
                "Snapshot repository publication directory resolved outside the expected path",
            ));
        }
        Ok(Self { handle, identity })
    }
}

pub(crate) struct SnapshotRepositoryBinding {
    header: File,
    identity: FileIdentity,
    digest: blake3::Hash,
    publication: [PublicationDirectory; 2],
}

pub(crate) struct SnapshotWriterLease {
    _writer: Writer,
    #[cfg(feature = "vss-broker-transport-lab")]
    root: PathBuf,
}

impl SnapshotWriterLease {
    pub(crate) fn acquire(root: &Location) -> io::Result<Self> {
        Ok(Self {
            _writer: Writer::acquire(Path::new(&root.path))?,
            #[cfg(feature = "vss-broker-transport-lab")]
            root: PathBuf::from(&root.path),
        })
    }

    #[cfg(feature = "vss-broker-transport-lab")]
    pub(crate) fn publish_fixture(
        &self,
        repository: &Repository,
        payload: &VssFixturePayload,
    ) -> io::Result<BackupReport> {
        if self.root != repository.root {
            return Err(bad(
                "Snapshot writer lease belongs to a different repository",
            ));
        }
        repository.backup_vss_fixture_locked(payload)
    }
}

fn read_header(file: &File) -> io::Result<Vec<u8>> {
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_HEADER_BYTES as u64 {
        return Err(bad("Invalid snapshot destination repository header"));
    }
    let mut bytes = Vec::new();
    file.take((MAX_HEADER_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_HEADER_BYTES {
        return Err(bad("Oversized snapshot destination repository header"));
    }
    Ok(bytes)
}

impl SnapshotRepositoryBinding {
    #[cfg(any(test, feature = "vss-broker-transport-lab"))]
    pub(crate) fn authenticate(root: &Location, secret: &[u8], recovery: bool) -> io::Result<Self> {
        Self::authenticate_repository(root, secret, recovery).map(|(binding, _)| binding)
    }

    pub(crate) fn authenticate_repository(
        root: &Location,
        secret: &[u8],
        recovery: bool,
    ) -> io::Result<(Self, Repository)> {
        let header = migrasoft_winfs::open_content(&Path::new(&root.path).join("repo.header"))?;
        let identity = migrasoft_winfs::inspect(&header)?.0;
        if identity.links != 1 {
            return Err(bad(
                "Snapshot destination repository header must have one link",
            ));
        }
        let bytes = read_header(&header)?;
        // Bind the writer to the same retained header that supplies the approval.
        let (repo, key) = Repository::unlock_header(&bytes, secret, recovery)?;
        let path = PathBuf::from(&root.path);
        validate_repository_directories(&path)?;
        let [objects, commits] = PUBLICATION_DIRECTORIES;
        let publication = [
            PublicationDirectory::open(root, objects)?,
            PublicationDirectory::open(root, commits)?,
        ];
        Ok((
            Self {
                header,
                identity,
                digest: blake3::hash(&bytes),
                publication,
            },
            Repository {
                root: path,
                repo,
                key,
            },
        ))
    }

    pub(crate) fn approval_identity(&self) -> RepositoryApprovalIdentity {
        let fields = |identity: &FileIdentity| {
            (
                identity.volume_serial,
                identity.file_index,
                identity.links,
                identity.attributes,
            )
        };
        (
            *self.digest.as_bytes(),
            [
                fields(&self.identity),
                fields(&self.publication[0].identity),
                fields(&self.publication[1].identity),
            ],
        )
    }

    pub(crate) fn verify_at(&self, root: &Location) -> io::Result<()> {
        let observed = migrasoft_winfs::open_content(&Path::new(&root.path).join("repo.header"))?;
        if migrasoft_winfs::inspect(&self.header)?.0 != self.identity
            || migrasoft_winfs::inspect(&observed)?.0 != self.identity
            || blake3::hash(&read_header(&observed)?) != self.digest
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Snapshot destination repository header changed",
            ));
        }
        for (pinned, name) in self.publication.iter().zip(PUBLICATION_DIRECTORIES) {
            let current = PublicationDirectory::open(root, name)?;
            if migrasoft_winfs::inspect(&pinned.handle)?.0 != pinned.identity
                || current.identity != pinned.identity
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Snapshot repository publication directory changed",
                ));
            }
        }
        Ok(())
    }
}
