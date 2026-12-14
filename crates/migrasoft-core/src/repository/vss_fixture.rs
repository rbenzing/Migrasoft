//! Disposable-VM repository acceptance for two fixed synthetic byte strings.
//! The requester verifies shadow handles and owns the snapshot lifetime.
use super::*;

const MAIN: &[u8] = b"migrasoft snapshot original";
const NESTED: &[u8] = b"migrasoft nested snapshot fixture";

pub struct VssFixturePayload {
    main: [u8; MAIN.len()],
    nested: [u8; NESTED.len()],
    main_times: BasicTimes,
    nested_times: BasicTimes,
}

impl VssFixturePayload {
    pub fn read_frame(reader: &mut impl Read) -> io::Result<Self> {
        const MAGIC: &[u8; 4] = b"MVF2";
        const HEADER: usize = MAGIC.len() + 4 * 8;
        const EXPECTED: usize = HEADER + MAIN.len() + NESTED.len();
        let mut bytes = Vec::with_capacity(EXPECTED + 1);
        reader.take((EXPECTED + 1) as u64).read_to_end(&mut bytes)?;
        if bytes.len() != EXPECTED || !bytes.starts_with(MAGIC) {
            return Err(bad("Invalid synthetic fixture frame"));
        }
        let (main, nested) = bytes[HEADER..].split_at(MAIN.len());
        if main != MAIN || nested != NESTED {
            return Err(bad("Unexpected synthetic snapshot contents"));
        }
        let (main_times, nested_times) = bytes[MAGIC.len()..HEADER].split_at(16);
        Ok(Self {
            main_times: decode_times(main_times)?,
            nested_times: decode_times(nested_times)?,
            main: main
                .try_into()
                .map_err(|_| bad("Invalid main synthetic payload size"))?,
            nested: nested
                .try_into()
                .map_err(|_| bad("Invalid nested synthetic payload size"))?,
        })
    }
    #[cfg(all(windows, feature = "vss-lab"))]
    pub fn verify_restored_times(&self, root: &Path) -> io::Result<()> {
        for (name, expected) in [
            ("fixture.txt", &self.main_times),
            ("nested/second.txt", &self.nested_times),
        ] {
            let metadata = checked_meta(&root.join(name))?;
            let actual = timestamps::capture(&metadata)?
                .ok_or_else(|| bad("Missing restored fixture timestamps"))?;
            if !metadata.is_file()
                || actual.created != expected.created
                || actual.modified != expected.modified
            {
                return Err(bad(
                    "Restored synthetic fixture timestamps differ from the snapshot",
                ));
            }
        }
        Ok(())
    }
}

fn decode_times(bytes: &[u8]) -> io::Result<BasicTimes> {
    let ticks = |raw: &[u8]| {
        raw.try_into()
            .map(u64::from_be_bytes)
            .map_err(|_| bad("Invalid FILETIME field size"))
    };
    let (created, modified) = bytes.split_at(8);
    let times = BasicTimes {
        created: ticks(created)?,
        modified: ticks(modified)?,
        attributes: None,
        ntfs_compressed: None,
        sparse_ranges: None,
    };
    times.validate()?;
    Ok(times)
}

#[cfg(any(
    test,
    all(
        windows,
        any(feature = "vss-lab", feature = "vss-broker-transport-lab")
    )
))]
impl Repository {
    /// Publish one synthetic fixture from bytes read and verified by the requester.
    /// No source path or Windows handle is accepted by this repository API.
    #[cfg(all(windows, feature = "vss-lab"))]
    pub fn backup_vss_fixture(&self, payload: &VssFixturePayload) -> io::Result<BackupReport> {
        let _lock = Writer::acquire(&self.root)?;
        self.backup_vss_fixture_locked(payload)
    }

    pub(super) fn backup_vss_fixture_locked(
        &self,
        payload: &VssFixturePayload,
    ) -> io::Result<BackupReport> {
        if self.list_locked()?.len() >= MAX_GENERATIONS {
            return Err(bad("generation limit"));
        }

        let mut new_chunks = 0;
        let mut file = |path: &[&str], bytes: &[u8], times: &BasicTimes| -> io::Result<Entry> {
            let (id, created) = self.put_chunk(bytes)?;
            new_chunks += u64::from(created);
            Ok(Entry {
                path: path.iter().map(|name| (*name).to_owned()).collect(),
                directory: false,
                size: bytes.len() as u64,
                chunks: vec![id],
                digest: blake3::hash(bytes).to_hex().to_string(),
                times: Some(times.clone()),
                named_streams: vec![],
                permissions: None,
            })
        };
        let id = hex::encode(crypt(crypto::random::<16>())?);
        let timestamp = now()?;
        let entries = vec![
            file(&["fixture.txt"], &payload.main, &payload.main_times)?,
            Entry {
                path: vec!["nested".into()],
                directory: true,
                size: 0,
                chunks: vec![],
                digest: String::new(),
                times: None,
                named_streams: vec![],
                permissions: None,
            },
            file(
                &["nested", "second.txt"],
                &payload.nested,
                &payload.nested_times,
            )?,
        ];
        let generation = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id,
            timestamp,
            entries,
        };
        generation.validate(&generation.id)?;
        self.verify_loaded(&generation)?;
        let data = json(serde_json::to_vec(&generation))?;
        publish(
            &self.root.join("commits"),
            &generation.id,
            &crypt(crypto::seal(&self.key, &self.repo, &data))?,
        )?;
        Ok(BackupReport {
            generation: generation.summary(),
            new_chunks,
            reused_chunks: 2 - new_chunks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_exact_synthetic_frame() {
        let values = [133_900_000_000_000_001u64, 133_900_000_000_000_002, 31, 47];
        let mut frame = b"MVF2".to_vec();
        for value in values {
            frame.extend(value.to_be_bytes());
        }
        frame.extend(MAIN);
        frame.extend(NESTED);
        let parsed = VssFixturePayload::read_frame(&mut frame.as_slice()).unwrap();
        assert_eq!(parsed.main.as_slice(), MAIN);
        assert_eq!(parsed.nested.as_slice(), NESTED);
        assert_eq!(
            [
                parsed.main_times.created,
                parsed.main_times.modified,
                parsed.nested_times.created,
                parsed.nested_times.modified
            ],
            values
        );
        for (index, invalid) in [0u64, u64::MAX, 1u64 << 63].into_iter().enumerate() {
            let mut changed = frame.clone();
            let offset = 4 + index * 8;
            changed[offset..offset + 8].copy_from_slice(&invalid.to_be_bytes());
            assert!(VssFixturePayload::read_frame(&mut changed.as_slice()).is_err());
        }
        assert!(VssFixturePayload::read_frame(&mut &frame[..frame.len() - 1]).is_err());

        let mut tailed = frame.clone();
        tailed.push(0);
        assert!(VssFixturePayload::read_frame(&mut tailed.as_slice()).is_err());

        let mut bad_magic = frame.clone();
        bad_magic[0] = b'X';
        assert!(VssFixturePayload::read_frame(&mut bad_magic.as_slice()).is_err());

        let mut changed_payload = frame;
        changed_payload[36] = b'X';
        assert!(VssFixturePayload::read_frame(&mut changed_payload.as_slice()).is_err());
    }

    #[test]
    fn locked_fixture_commit_preserves_the_frame_and_releases_for_verification() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, _) =
            Repository::create(&dir.path().join("repo"), b"disposable test password", false)
                .unwrap();
        let ticks = [133_900_000_000_000_001u64, 133_900_000_000_000_002, 31, 47];
        let mut frame = b"MVF2".to_vec();
        for tick in ticks {
            frame.extend(tick.to_be_bytes());
        }
        frame.extend(MAIN);
        frame.extend(NESTED);
        let fixture = VssFixturePayload::read_frame(&mut frame.as_slice()).unwrap();
        let writer = Writer::acquire(&repo.root).unwrap();
        let report = repo.backup_vss_fixture_locked(&fixture).unwrap();
        assert!(
            repo.verify(&report.generation.id).is_err(),
            "writer must still lock out readers"
        );
        drop(writer);
        let summary = repo.verify(&report.generation.id).unwrap();
        assert_eq!(
            (summary.files, summary.directories, summary.bytes),
            (2, 1, 60)
        );
        let generation = {
            let _reader = Reader::acquire(&repo.root).unwrap();
            repo.generation_locked(&summary.id).unwrap()
        };
        let stored = [&generation.entries[0], &generation.entries[2]];
        assert_eq!(stored[0].times.as_ref().unwrap().modified, ticks[1]);
        assert_eq!(stored[1].times.as_ref().unwrap().modified, ticks[3]);
        assert_eq!(repo.list().unwrap().len(), 1);
    }
}
