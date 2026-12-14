//! The elevated worker owns the snapshot set. The current user walks the
//! approved shadows and writes authenticated repository objects.
use super::*;
use crate::snapshot_plan::{Location, Preview};

#[derive(Debug, Serialize)]
pub struct SnapshotBackupPreview {
    pub locations: Preview,
    pub sources: Vec<Location>,
    pub components: bool,
    pub approval: String,
}

#[cfg(all(windows, feature = "vss-production"))]
mod native {
    use super::*;
    use crate::snapshot_plan::GuardedPlan;
    use migrasoft_winfs::broker::{JournalScope, MAX_SNAPSHOT_ROOTS, SnapshotRoot};

    struct Prepared {
        repository: Repository,
        locations: Vec<GuardedPlan>,
        binding: snapshot_binding::SnapshotRepositoryBinding,
        roots: Vec<SnapshotRoot>,
        preview: SnapshotBackupPreview,
    }

    fn prepare(
        sources: &[String],
        repository_path: &str,
        secret: &[u8],
        recovery: bool,
        components: bool,
    ) -> io::Result<Prepared> {
        if sources.is_empty() || sources.len() > MAX_SNAPSHOT_ROOTS {
            return Err(bad("Select one to eight source folders"));
        }
        let mut locations = Vec::with_capacity(sources.len());
        let mut roots = Vec::with_capacity(sources.len());
        let mut observed: Vec<Preview> = Vec::with_capacity(sources.len());
        for source in sources {
            let guard = GuardedPlan::open(source, repository_path)?;
            let preview = guard.observe()?;
            if !preview.candidate {
                return Err(bad(preview.note));
            }
            let letter = char::from(source.as_bytes()[0].to_ascii_uppercase());
            let scope = JournalScope::observe(letter)?;
            let path = Path::new(&preview.source.path);
            if preview.source.volume != scope.volume_guid()
                || preview.source.serial != scope.serial()
            {
                return Err(bad("Each snapshot source needs a fixed NTFS drive letter"));
            }
            if observed.iter().any(|other| {
                let previous = Path::new(&other.source.path);
                other.destination != preview.destination
                    || within(previous, path)
                    || within(path, previous)
            }) {
                return Err(bad(
                    "Snapshot roots must be disjoint and use the same repository",
                ));
            }
            roots.push(SnapshotRoot {
                scope,
                relative: preview.source.relative.clone(),
            });
            locations.push(guard);
            observed.push(preview);
        }
        let (binding, repository) =
            snapshot_binding::SnapshotRepositoryBinding::authenticate_repository(
                &observed[0].destination,
                secret,
                recovery,
            )?;
        let bytes = json(serde_json::to_vec(&(
            "VSS folder set v2",
            &observed,
            components,
            binding.approval_identity(),
        )))?;
        let approval = blake3::keyed_hash(&repository.key, &bytes)
            .to_hex()
            .to_string();
        let sources = observed.iter().map(|item| item.source.clone()).collect();
        let preview = SnapshotBackupPreview {
            locations: observed.remove(0),
            sources,
            components,
            approval,
        };
        Ok(Prepared {
            repository,
            locations,
            binding,
            roots,
            preview,
        })
    }

    fn shadow_path(device: u32, source: &Location) -> io::Result<(PathBuf, File)> {
        use migrasoft_winfs::{open_directory_list_guard, volume::verify_shadow_directory};
        if device == 0 {
            return Err(bad("Invalid VSS shadow device"));
        }
        let mut path = PathBuf::from(format!(
            r"\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy{device}\"
        ));
        for component in source.relative.split('\\') {
            if !valid_component(component) {
                return Err(bad("Unsafe snapshot source path"));
            }
            path.push(component);
            if !checked_meta(&path)?.is_dir() {
                return Err(bad("Snapshot source is not an ordinary directory"));
            }
        }
        let directory = open_directory_list_guard(&path)?;
        let index = source
            .file_index
            .parse::<u64>()
            .map_err(|_| bad("Invalid snapshot source identity"))?;
        verify_shadow_directory(&directory, device, &source.relative, source.serial, index)?;
        Ok((path, directory))
    }

    fn directory_entry(path: Vec<String>, times: Option<BasicTimes>) -> Entry {
        Entry {
            path,
            directory: true,
            size: 0,
            chunks: vec![],
            digest: String::new(),
            times,
            named_streams: vec![],
            permissions: None,
        }
    }

    fn stage(
        repository: &Repository,
        devices: &[u32],
        sources: &[Location],
        wrapped: bool,
    ) -> io::Result<(BackupReport, Generation)> {
        if devices.len() != sources.len() {
            return Err(bad("Unexpected VSS snapshot device count"));
        }
        let mut paths = Vec::new();
        let mut guards = Vec::new();
        for (&device, source) in devices.iter().zip(sources) {
            let (path, directory) = shadow_path(device, source)?;
            paths.push(path);
            guards.push(directory);
        }
        let id = hex::encode(crypt(crypto::random::<16>())?);
        let mut generation = Generation {
            id,
            timestamp: now()?,
            entries: Vec::new(),
            hard_links: Vec::new(),
            usn_index: None,
            personal_origin: None,
        };
        let mut counts = (0, 0);
        let mut budget = CaptureBudget::new();
        budget.hard_links = Some(hard_links::Capture::default());
        for (index, shadow) in paths.iter().enumerate() {
            let mut prefix = Vec::new();
            if wrapped {
                if generation.entries.len() >= MAX_ENTRIES {
                    return Err(bad("Snapshot entry limit"));
                }
                prefix.push(format!("Source-{}", index + 1));
                let times = timestamps::capture(&capture_meta(shadow)?)?;
                let entry = directory_entry(prefix.clone(), times);
                Repository::budget(&entry, &mut budget.manifest_bytes)?;
                generation.entries.push(entry);
            }
            repository.walk(
                shadow,
                &mut prefix,
                &mut generation.entries,
                &mut counts,
                &mut budget,
                false,
            )?;
        }
        if let Some(links) = budget.hard_links {
            generation.hard_links = links.finish_shadow(&paths, wrapped, &generation.entries)?;
        }
        for (&device, source) in devices.iter().zip(sources) {
            shadow_path(device, source)?;
        }
        generation.validate(&generation.id)?;
        repository.verify_loaded(&generation)?;
        let report = BackupReport {
            generation: generation.summary(),
            new_chunks: counts.0,
            reused_chunks: counts.1,
        };
        Ok((report, generation))
    }

    fn add_metadata(
        repository: &Repository,
        generation: &mut Generation,
        report: &mut BackupReport,
        bytes: &[u8],
        sources: &[Location],
        components: bool,
    ) -> io::Result<()> {
        let folder = String::from("VSS-Writers");
        generation
            .entries
            .push(directory_entry(vec![folder.clone()], None));
        let mut cursor = bytes;
        let mut documents = Vec::new();
        while !cursor.is_empty() {
            let (length, rest) = cursor
                .split_first_chunk::<4>()
                .ok_or_else(|| bad("Truncated VSS metadata"))?;
            let size = u32::from_le_bytes(*length) as usize;
            if size < 4
                || size % 2 != 0
                || rest.get(..2) != Some(&[0xff, 0xfe])
                || documents.len() == 17
            {
                return Err(bad("Invalid VSS metadata document"));
            }
            let (data, remaining) = rest
                .split_at_checked(size)
                .ok_or_else(|| bad("Truncated VSS metadata document"))?;
            let name = if documents.is_empty() {
                "BackupComponents.xml".to_string()
            } else {
                format!("Writer-{}.xml", documents.len())
            };
            documents.push((name, data));
            cursor = remaining;
        }
        if components && documents.len() < 2 {
            return Err(bad("Missing VSS writer documents"));
        }
        let map: Vec<_> = sources
            .iter()
            .enumerate()
            .map(|(i, source)| (format!("Source-{}", i + 1), source))
            .collect();
        let map = json(serde_json::to_vec_pretty(&map))?;
        documents.push(("SourceFolders.json".into(), &map));
        for (name, data) in documents {
            if report.new_chunks + report.reused_chunks >= MAX_CHUNK_REFS {
                return Err(bad("VSS metadata exceeds generation chunk reference limit"));
            }
            let (id, new) = repository.put_chunk(data)?;
            if new {
                report.new_chunks += 1;
            } else {
                report.reused_chunks += 1;
            }
            generation.entries.push(Entry {
                path: vec![folder.clone(), name],
                directory: false,
                size: data.len() as u64,
                chunks: vec![id],
                digest: blake3::hash(data).to_hex().to_string(),
                times: None,
                named_streams: vec![],
                permissions: None,
            });
        }
        generation.validate(&generation.id)?;
        // Verify only the appended metadata here. All folder contents were already authenticated while the snapshot was active.
        for entry in generation
            .entries
            .iter()
            .filter(|entry| !entry.directory && entry.path[0] == folder)
        {
            repository.stream_file(entry, io::sink())?;
        }
        report.generation = generation.summary();
        Ok(())
    }

    pub fn preview_snapshot_backup(
        sources: &[String],
        path: &str,
        secret: &[u8],
        recovery: bool,
        components: bool,
    ) -> io::Result<SnapshotBackupPreview> {
        Ok(prepare(sources, path, secret, recovery, components)?.preview)
    }

    pub fn run_snapshot_backup(
        sources: &[String],
        path: &str,
        secret: &[u8],
        recovery: bool,
        components: bool,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<Option<BackupReport>> {
        if !confirmed {
            return Err(bad("Explicit snapshot backup approval required"));
        }
        let Prepared {
            repository,
            locations,
            binding,
            roots,
            preview,
        } = prepare(sources, path, secret, recovery, components)?;
        if preview.approval != approval {
            return Err(bad("Snapshot plan or repository changed; preview again"));
        }
        let _writer =
            snapshot_binding::SnapshotWriterLease::acquire(&preview.locations.destination)?;
        if repository.list_locked()?.len() >= MAX_GENERATIONS {
            return Err(bad("Generation limit"));
        }
        let verify_plan = || -> io::Result<()> {
            for (guard, source) in locations.iter().zip(&preview.sources) {
                let observed = guard.observe()?;
                if observed.source != *source
                    || observed.destination != preview.locations.destination
                {
                    return Err(bad("Snapshot backup locations changed"));
                }
            }
            binding.verify_at(&preview.locations.destination)
        };
        verify_plan()?;
        let instance = hex::encode(crypt(crypto::random::<16>())?);
        let nonce = crypt(crypto::random::<32>())?;
        let mut challenge = [0; 20];
        challenge
            .copy_from_slice(&blake3::keyed_hash(&nonce, approval.as_bytes()).as_bytes()[..20]);
        let wrapped = components || roots.len() > 1;
        let mut staged = None;
        let Some(metadata) = migrasoft_winfs::broker::folder_snapshot(
            &instance,
            &challenge,
            &roots,
            components,
            &mut |devices| {
                verify_plan()?;
                let (report, generation) = stage(&repository, devices, &preview.sources, wrapped)?;
                if wrapped
                    && (generation.entries.len() + 19 > MAX_ENTRIES
                        || report.new_chunks + report.reused_chunks + 18 > MAX_CHUNK_REFS
                        || report.generation.bytes > MAX_BYTES - 2 * 1024 * 1024
                        || json(serde_json::to_vec(&generation))?.len()
                            > crypto::MAX_OBJECT - 16 * 1024)
                {
                    return Err(bad(
                        "Snapshot generation has insufficient room for its source map and writer metadata",
                    ));
                }
                staged = Some((report, generation));
                Ok(())
            },
        )?
        else {
            return Ok(None);
        };
        verify_plan()?;
        let (mut report, mut generation) =
            staged.ok_or_else(|| bad("No staged snapshot generation"))?;
        if wrapped {
            add_metadata(
                &repository,
                &mut generation,
                &mut report,
                &metadata,
                &preview.sources,
                components,
            )?;
        }
        let data = json(serde_json::to_vec(&generation))?;
        if data.len() > crypto::MAX_OBJECT {
            return Err(bad("Snapshot manifest exceeds the repository limit"));
        }
        publish(
            &repository.root.join("commits"),
            &generation.id,
            &crypt(crypto::seal(&repository.key, &repository.repo, &data))?,
        )?;
        Ok(Some(report))
    }

    pub fn snapshot_backup_worker(id: &str, parent: u32) -> io::Result<()> {
        migrasoft_winfs::broker::worker_folder_snapshot(id, parent)
    }
}

#[cfg(all(windows, feature = "vss-production"))]
pub use native::{preview_snapshot_backup, run_snapshot_backup, snapshot_backup_worker};

#[cfg(not(all(windows, feature = "vss-production")))]
pub fn preview_snapshot_backup(
    _: &[String],
    _: &str,
    _: &[u8],
    _: bool,
    _: bool,
) -> io::Result<SnapshotBackupPreview> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "VSS folder backup requires the Windows desktop build",
    ))
}
#[cfg(not(all(windows, feature = "vss-production")))]
pub fn run_snapshot_backup(
    _: &[String],
    _: &str,
    _: &[u8],
    _: bool,
    _: bool,
    _: &str,
    _: bool,
) -> io::Result<Option<BackupReport>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "VSS folder backup requires the Windows desktop build",
    ))
}
