//! Encrypted immutable recovery records for approved Windows preference writes.
use super::*;
use crate::preference_restore::Checkpoint;

const NAME: &str = "migrasoft-preference-checkpoint-v1.json";
const LIMIT: usize = 16 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaggedCheckpoint {
    checkpoint: Checkpoint,
    tag: String,
}

impl Repository {
    pub(crate) fn save_preference_checkpoint(&self, checkpoint: &Checkpoint) -> io::Result<String> {
        checkpoint.validate()?;
        let tag = self.preference_checkpoint_tag(checkpoint)?;
        let data = Zeroizing::new(json(serde_json::to_vec(&TaggedCheckpoint {
            checkpoint: checkpoint.clone(),
            tag,
        }))?);
        if data.len() > LIMIT {
            return Err(bad("Preference checkpoint size limit"));
        }
        Ok(self
            .commit_app_data(vec![(NAME.into(), data)])?
            .generation
            .id)
    }

    pub(crate) fn read_preference_checkpoint(&self, id: &str) -> io::Result<Checkpoint> {
        self.with_preference_checkpoint(id, Ok)
    }

    pub(crate) fn with_preference_checkpoint<T>(
        &self,
        id: &str,
        operation: impl FnOnce(Checkpoint) -> io::Result<T>,
    ) -> io::Result<T> {
        let _reader = Reader::acquire(&self.root)?;
        let generation = self.generation_locked(id)?;
        let entry = Self::preference_checkpoint_entry(&generation)
            .ok_or_else(|| bad("Select a preference recovery checkpoint"))?;
        let checkpoint = self
            .decode_preference_checkpoint(entry)?
            .ok_or_else(|| bad("Generation was not created as a preference recovery checkpoint"))?;
        operation(checkpoint)
    }

    pub(crate) fn preference_checkpoints(&self) -> io::Result<Vec<Summary>> {
        let _reader = Reader::acquire(&self.root)?;
        let mut checkpoints = Vec::new();
        for summary in self.list_locked()? {
            if summary.files == 1 && summary.directories == 0 && summary.bytes <= LIMIT as u64 {
                let generation = self.generation_locked(&summary.id)?;
                if let Some(entry) = Self::preference_checkpoint_entry(&generation)
                    && self.decode_preference_checkpoint(entry)?.is_some()
                {
                    checkpoints.push(summary);
                }
            }
        }
        Ok(checkpoints)
    }

    fn preference_checkpoint_tag(&self, checkpoint: &Checkpoint) -> io::Result<String> {
        let bytes = Zeroizing::new(json(serde_json::to_vec(checkpoint))?);
        let mut hash = blake3::Hasher::new_keyed(&self.key);
        hash.update(b"Migrasoft Windows preference checkpoint v1\0");
        hash.update(&self.repo);
        hash.update(&bytes);
        Ok(hash.finalize().to_hex().to_string())
    }

    fn decode_preference_checkpoint(&self, entry: &Entry) -> io::Result<Option<Checkpoint>> {
        let mut bytes = Zeroizing::new(Vec::new());
        self.stream_file(entry, &mut *bytes)?;
        let Ok(tagged) = serde_json::from_slice::<TaggedCheckpoint>(&bytes) else {
            return Ok(None);
        };
        if self.preference_checkpoint_tag(&tagged.checkpoint)? != tagged.tag {
            return Ok(None);
        }
        tagged.checkpoint.validate()?;
        Ok(Some(tagged.checkpoint))
    }

    pub(crate) fn preference_approval(&self, data: &[u8]) -> io::Result<String> {
        let path = self
            .root
            .to_str()
            .ok_or_else(|| bad("Non-Unicode repository path"))?;
        let mut hash = blake3::Hasher::new_keyed(&self.key);
        hash.update(b"Migrasoft Windows preference approval v2\0");
        hash.update(&self.repo);
        hash.update(&(path.len() as u64).to_le_bytes());
        hash.update(path.as_bytes());
        hash.update(data);
        Ok(hash.finalize().to_hex().to_string())
    }

    fn preference_checkpoint_entry(generation: &Generation) -> Option<&Entry> {
        let [entry] = generation.entries.as_slice() else {
            return None;
        };
        (!entry.directory
            && entry.path.as_slice() == [NAME]
            && entry.size <= LIMIT as u64
            && entry.named_streams.is_empty())
        .then_some(entry)
    }
}
