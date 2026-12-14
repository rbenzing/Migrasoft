//! Explicit account mappings for authenticated personal backups.
use super::*;
#[cfg(any(windows, test))]
use crate::profile_map::{valid_account_sid, valid_profile_path};

#[cfg(any(windows, test))]
const RECORD_NAME: &str = "migrasoft-profile-mapping-v1.json";
#[cfg(any(windows, test))]
const RECORD_LIMIT: usize = 128 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MappingDestination {
    pub sid: String,
    pub path: String,
    volume_guid: String,
    volume_serial: u32,
    directory_id: u64,
}

#[derive(Debug, Serialize)]
pub struct MappingPreview {
    pub generation: String,
    pub source_sid: String,
    pub source_path: String,
    pub destination: MappingDestination,
    pub approval: String,
}

#[derive(Debug, Serialize)]
pub struct SavedMapping {
    pub id: String,
    pub generation: String,
    pub source_sid: String,
    pub destination: MappingDestination,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mapping {
    source_generation: String,
    source_manifest: String,
    source_sid: String,
    source_path: String,
    destination: MappingDestination,
}

#[cfg(any(windows, test))]
impl Mapping {
    fn validate(&self) -> io::Result<()> {
        if !valid_id(&self.source_generation, 32)
            || !valid_id(&self.source_manifest, 64)
            || !valid_account_sid(&self.source_sid)
            || !valid_profile_path(&self.source_path)
            || !valid_account_sid(&self.destination.sid)
            || !valid_profile_path(&self.destination.path)
            || self.destination.volume_guid.is_empty()
            || self.destination.volume_guid.len() > 64
        {
            return Err(bad("Invalid account mapping record"));
        }
        Ok(())
    }

    fn new(generation: &Generation, destination: MappingDestination) -> io::Result<Self> {
        let origin = generation
            .personal_origin
            .as_ref()
            .ok_or_else(|| bad("The selected backup has no authenticated account provenance"))?;
        let mapping = Self {
            source_generation: generation.id.clone(),
            source_manifest: Self::manifest_digest(generation)?,
            source_sid: origin.source_sid.clone(),
            source_path: origin.source_profile.clone(),
            destination,
        };
        mapping.validate()?;
        Ok(mapping)
    }

    fn manifest_digest(generation: &Generation) -> io::Result<String> {
        Ok(blake3::hash(&json(serde_json::to_vec(generation))?)
            .to_hex()
            .to_string())
    }

    fn verify(&self, generation: &Generation, destination: &MappingDestination) -> io::Result<()> {
        if self != &Self::new(generation, destination.clone())? {
            return Err(bad(
                "Account mapping does not match this backup and signed-in Windows profile",
            ));
        }
        Ok(())
    }
}

#[cfg(any(windows, test))]
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaggedMapping {
    mapping: Mapping,
    tag: String,
}

#[cfg(windows)]
impl MappingDestination {
    fn observe(sid: &str, path: &str) -> io::Result<Self> {
        if !valid_account_sid(sid)
            || !valid_profile_path(path)
            || !migrasoft_winfs::local_drive(path)
        {
            return Err(bad(
                "Expected an initialized profile on an ordinary local drive",
            ));
        }
        let directory = existing_dir(Path::new(path))?;
        let handle = migrasoft_winfs::open_directory_guard(&directory)?;
        let volume = migrasoft_winfs::volume::directory_volume(&handle)?;
        let identity = migrasoft_winfs::inspect(&handle)?.0;
        if !matches!(volume.drive_type, 2 | 3) || volume.serial != identity.volume_serial {
            return Err(bad("Cannot verify a local profile directory identity"));
        }
        Ok(Self {
            sid: sid.into(),
            path: path.into(),
            volume_guid: volume.guid_root,
            volume_serial: identity.volume_serial,
            directory_id: identity.file_index,
        })
    }

    fn inventory() -> io::Result<Vec<Self>> {
        use std::collections::BTreeMap;
        use winreg::{
            RegKey,
            enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
        };
        let registry = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList",
            KEY_READ | KEY_WOW64_64KEY,
        )?;
        let profiles = crate::system::discover().profiles;
        let mut locations = BTreeMap::new();
        for profile in &profiles {
            *locations
                .entry(profile.path.to_uppercase())
                .or_insert(0usize) += 1;
        }
        let candidates: Vec<_> = profiles.into_iter()
            .filter(|profile| locations.get(&profile.path.to_uppercase()) == Some(&1))
            .filter(|profile| matches!(
                registry.open_subkey_with_flags(format!("{}.bak", profile.sid), KEY_READ | KEY_WOW64_64KEY),
                Err(error) if error.kind() == io::ErrorKind::NotFound
            ))
            .filter_map(|profile| Self::observe(&profile.sid, &profile.path).ok())
            .collect();
        let mut physical_locations = BTreeMap::new();
        for profile in &candidates {
            *physical_locations
                .entry((
                    profile.volume_guid.clone(),
                    profile.volume_serial,
                    profile.directory_id,
                ))
                .or_insert(0usize) += 1;
        }
        Ok(candidates
            .into_iter()
            .filter(|profile| {
                physical_locations.get(&(
                    profile.volume_guid.clone(),
                    profile.volume_serial,
                    profile.directory_id,
                )) == Some(&1)
            })
            .collect())
    }

    fn registered(sid: &str) -> io::Result<Self> {
        Self::inventory()?
            .into_iter()
            .find(|profile| profile.sid == sid)
            .ok_or_else(|| bad("The selected destination profile is unavailable or ambiguous"))
    }
}

#[cfg(any(windows, test))]
impl Repository {
    fn mapping_tag(&self, context: &[u8], mapping: &Mapping) -> io::Result<String> {
        let data = Zeroizing::new(json(serde_json::to_vec(mapping))?);
        let mut hash = blake3::Hasher::new_keyed(&self.key);
        hash.update(context);
        hash.update(&self.repo);
        hash.update(&data);
        Ok(hash.finalize().to_hex().to_string())
    }

    fn mapping_approval(&self, mapping: &Mapping) -> io::Result<String> {
        self.mapping_tag(b"Migrasoft profile mapping preview v1\0", mapping)
    }

    fn decode_mapping(&self, generation: &Generation) -> io::Result<Option<Mapping>> {
        let [entry] = generation.entries.as_slice() else {
            return Ok(None);
        };
        if entry.directory
            || entry.path.as_slice() != [RECORD_NAME]
            || entry.size > RECORD_LIMIT as u64
            || !entry.named_streams.is_empty()
        {
            return Ok(None);
        }
        let mut bytes = Zeroizing::new(Vec::new());
        self.stream_file(entry, &mut *bytes)?;
        let Ok(tagged) = serde_json::from_slice::<TaggedMapping>(&bytes) else {
            return Ok(None);
        };
        if self.mapping_tag(b"Migrasoft saved profile mapping v1\0", &tagged.mapping)? != tagged.tag
        {
            return Ok(None);
        }
        tagged.mapping.validate()?;
        Ok(Some(tagged.mapping))
    }

    fn commit_mapping(&self, lock: &Writer, mapping: &Mapping) -> io::Result<SavedMapping> {
        mapping.validate()?;
        for (id, saved) in self.account_mappings_locked()? {
            if saved == *mapping {
                return Ok(Self::mapping_summary(id, saved));
            }
        }
        let tag = self.mapping_tag(b"Migrasoft saved profile mapping v1\0", mapping)?;
        let data = Zeroizing::new(json(serde_json::to_vec(&TaggedMapping {
            mapping: mapping.clone(),
            tag,
        }))?);
        if data.len() > RECORD_LIMIT {
            return Err(bad("Account mapping record exceeds size limit"));
        }
        let id = self
            .commit_app_data_locked(lock, vec![(RECORD_NAME.into(), data)])?
            .generation
            .id;
        Ok(Self::mapping_summary(id, mapping.clone()))
    }

    fn account_mappings_locked(&self) -> io::Result<Vec<(String, Mapping)>> {
        let mut rows = Vec::new();
        for summary in self.list_locked()? {
            if summary.files != 1 || summary.directories != 0 || summary.bytes > RECORD_LIMIT as u64
            {
                continue;
            }
            if let Some(record) = self.decode_mapping(&self.generation_locked(&summary.id)?)? {
                rows.push((summary.id, record));
            }
        }
        Ok(rows)
    }

    fn mapping_summary(id: String, mapping: Mapping) -> SavedMapping {
        SavedMapping {
            id,
            generation: mapping.source_generation,
            source_sid: mapping.source_sid,
            destination: mapping.destination,
        }
    }
}

#[cfg(windows)]
impl Repository {
    /// Identify initialized, unambiguous profile registrations visible to the current operator.
    pub fn mapping_destinations() -> io::Result<Vec<MappingDestination>> {
        MappingDestination::inventory()
    }

    pub fn preview_account_mapping(
        &self,
        generation: &str,
        sid: &str,
    ) -> io::Result<MappingPreview> {
        let _reader = Reader::acquire(&self.root)?;
        let mapping = Mapping::new(
            &self.generation_locked(generation)?,
            MappingDestination::registered(sid)?,
        )?;
        let approval = self.mapping_approval(&mapping)?;
        Ok(MappingPreview {
            generation: mapping.source_generation,
            source_sid: mapping.source_sid,
            source_path: mapping.source_path,
            destination: mapping.destination,
            approval,
        })
    }

    pub fn save_account_mapping(
        &self,
        generation: &str,
        sid: &str,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<SavedMapping> {
        if !confirmed {
            return Err(bad("Explicit account mapping approval required"));
        }
        let lock = Writer::acquire(&self.root)?;
        let mapping = Mapping::new(
            &self.generation_locked(generation)?,
            MappingDestination::registered(sid)?,
        )?;
        if self.mapping_approval(&mapping)? != approval {
            return Err(bad(
                "The backup or destination profile changed; preview the mapping again",
            ));
        }
        self.commit_mapping(&lock, &mapping)
    }

    pub fn list_account_mappings(&self, source: &str) -> io::Result<Vec<SavedMapping>> {
        let _reader = Reader::acquire(&self.root)?;
        let generation = self.generation_locked(source)?;
        let digest = Mapping::manifest_digest(&generation)?;
        Ok(self
            .account_mappings_locked()?
            .into_iter()
            .filter(|(_, record)| {
                record.source_generation == source && record.source_manifest == digest
            })
            .map(|(id, record)| Self::mapping_summary(id, record))
            .collect())
    }

    // Caller holds a repository reader lease across mapping validation and use.
    pub(super) fn verify_merge_mapping(
        &self,
        generation: &Generation,
        id: &str,
        signed_in_sid: &str,
        signed_in_profile: &Path,
    ) -> io::Result<()> {
        let mapping = self
            .decode_mapping(&self.generation_locked(id)?)?
            .ok_or_else(|| bad("Expected an approved account mapping record"))?;
        let observed = MappingDestination::registered(signed_in_sid)?;
        if existing_dir(Path::new(&observed.path))? != signed_in_profile {
            return Err(bad(
                "Signed-in profile directory changed after registration lookup",
            ));
        }
        mapping.verify(generation, &observed)
    }
}

#[cfg(not(windows))]
impl Repository {
    pub fn mapping_destinations() -> io::Result<Vec<MappingDestination>> {
        Err(bad("Windows profile inventory required"))
    }
    pub fn preview_account_mapping(&self, _: &str, _: &str) -> io::Result<MappingPreview> {
        Err(bad("Windows required"))
    }
    pub fn save_account_mapping(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: bool,
    ) -> io::Result<SavedMapping> {
        Err(bad("Windows required"))
    }
    pub fn list_account_mappings(&self, _: &str) -> io::Result<Vec<SavedMapping>> {
        Err(bad("Windows required"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_is_an_encrypted_bound_record_and_refuses_forgery_or_drift() {
        let temp = tempfile::tempdir().unwrap();
        let (repo, _) =
            Repository::create(&temp.path().join("repo"), b"profile mapping test", false).unwrap();
        let origin = crate::known_folders::PersonalOrigin {
            source_sid: "S-1-5-21-100-200-300-1001".into(),
            source_profile: r"C:\Users\Source".into(),
            folders: vec!["Documents".into()],
        };
        let mut generation = Generation {
            id: "a".repeat(32),
            timestamp: 1,
            entries: vec![],
            usn_index: None,
            hard_links: vec![],
            personal_origin: Some(origin),
        };
        let mut profile = MappingDestination {
            sid: "S-1-5-21-50-60-70-1001".into(),
            path: r"D:\Users\Destination".into(),
            volume_guid: "fixture-volume".into(),
            volume_serial: 1,
            directory_id: 2,
        };
        let mapping = Mapping::new(&generation, profile.clone()).unwrap();
        let preview = repo.mapping_approval(&mapping).unwrap();
        let saved = {
            let lock = Writer::acquire(&repo.root).unwrap();
            repo.commit_mapping(&lock, &mapping).unwrap()
        };
        assert_eq!(saved.destination, profile);
        {
            let lock = Writer::acquire(&repo.root).unwrap();
            assert_eq!(repo.commit_mapping(&lock, &mapping).unwrap().id, saved.id);
        }
        let record = repo.generation(&saved.id).unwrap();
        assert_eq!(repo.decode_mapping(&record).unwrap(), Some(mapping.clone()));
        assert!(mapping.verify(&generation, &profile).is_ok());

        profile.directory_id += 1;
        assert!(mapping.verify(&generation, &profile).is_err());
        assert_ne!(
            repo.mapping_approval(&Mapping::new(&generation, profile).unwrap())
                .unwrap(),
            preview
        );
        generation.timestamp += 1;
        assert!(mapping.verify(&generation, &saved.destination).is_err());

        let fake = TaggedMapping {
            mapping,
            tag: preview,
        };
        let data = Zeroizing::new(serde_json::to_vec(&fake).unwrap());
        let fake = repo
            .commit_app_data(vec![(RECORD_NAME.into(), data)])
            .unwrap();
        assert!(
            repo.decode_mapping(&repo.generation(&fake.generation.id).unwrap())
                .unwrap()
                .is_none()
        );
    }
}
