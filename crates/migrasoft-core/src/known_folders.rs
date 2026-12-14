//! Read-only current-user known folder discovery. Never creates, hydrates or elevates.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io};
pub(crate) const FOLDERS: [(&str, u128); 8] = [
    ("Desktop", 0xB4BFCC3A_DB2C_424C_B029_7FE99A87C641),
    ("Documents", 0xFDD39AD0_238F_46AF_ADB4_6C85480369C7),
    ("Downloads", 0x374DE290_123F_4565_9164_39C4925E467B),
    ("Music", 0x4BD8D571_6D19_48D3_BE97_422220080E43),
    ("Pictures", 0x33E28130_4E1E_4676_835A_98395C3BC3BB),
    ("Videos", 0x18989B1D_99B5_455B_841C_AB7C74E4DDFC),
    ("Favorites", 0x1777F761_68AD_4D8A_87BD_30B759FA33DD),
    ("Saved Games", 0x4C5C32FF_BB9D_43B0_B5B4_2D72E54EAAA4),
];
#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub id: String,
    pub path: Option<String>,
    pub warning: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub id: String,
    pub path: String,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Preview {
    pub folders: Vec<Selection>,
    pub origin: PersonalOrigin,
    pub approval: String,
}
/// Authenticated capture provenance, not proof of account ownership or a Windows credential.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PersonalOrigin {
    pub source_sid: String,
    pub source_profile: String,
    pub folders: Vec<String>,
}
impl PersonalOrigin {
    pub(crate) fn validate(&self, entries: &[crate::repository::Entry]) -> io::Result<()> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid personal capture provenance",
            )
        };
        if !crate::profile_map::valid_account_sid(&self.source_sid)
            || !crate::profile_map::valid_profile_path(&self.source_profile)
        {
            return Err(invalid());
        }
        let selected = selected_ids(&self.folders)?;
        if !self.folders.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(invalid());
        }
        let mut roots = BTreeSet::new();
        for entry in entries {
            let first = entry.path.first().ok_or_else(invalid)?;
            if !selected.contains(first.as_str()) || entry.permissions.is_some() {
                return Err(invalid());
            }
            if entry.path.len() == 1 && (!entry.directory || !roots.insert(first.as_str())) {
                return Err(invalid());
            }
        }
        if roots != selected {
            return Err(invalid());
        }
        Ok(())
    }
}
pub(crate) fn selected_ids(ids: &[String]) -> io::Result<BTreeSet<&str>> {
    let set: BTreeSet<_> = ids.iter().map(String::as_str).collect();
    if set.is_empty()
        || set.len() != ids.len()
        || set.len() > FOLDERS.len()
        || set
            .iter()
            .any(|id| !FOLDERS.iter().any(|(name, _)| name == id))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select unique supported personal folders",
        ));
    }
    Ok(set)
}
#[cfg(windows)]
pub(crate) fn resolve_root(p: &str) -> io::Result<std::path::PathBuf> {
    if !crate::profile_map::valid_profile_path(p) || !migrasoft_winfs::local_drive(p) {
        return Err(io::Error::other("Not an ordinary local drive path"));
    }
    let canonical = crate::repository::existing_dir(std::path::Path::new(p))?;
    let text = canonical
        .to_str()
        .ok_or_else(|| io::Error::other("Non-Unicode canonical folder"))?;
    let ordinary = text.strip_prefix(r"\\?\").unwrap_or(text);
    if !crate::profile_map::valid_profile_path(ordinary) || !migrasoft_winfs::local_drive(ordinary)
    {
        return Err(io::Error::other("Not a canonical local drive folder"));
    }
    Ok(canonical)
}
#[cfg(not(windows))]
pub(crate) fn resolve_root(_p: &str) -> io::Result<std::path::PathBuf> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows required",
    ))
}
#[cfg(windows)]
pub fn discover() -> Vec<Folder> {
    FOLDERS
        .iter()
        .map(|(id, guid)| {
            let result = migrasoft_winfs::known_folder(*guid).and_then(|p| {
                resolve_root(&p)?;
                Ok(p)
            });
            match result {
                Ok(path) => Folder {
                    id: id.to_string(),
                    path: Some(path),
                    warning: None,
                },
                Err(e) => Folder {
                    id: id.to_string(),
                    path: None,
                    warning: Some(e.to_string()),
                },
            }
        })
        .collect()
}
#[cfg(not(windows))]
pub fn discover() -> Vec<Folder> {
    FOLDERS
        .iter()
        .map(|(id, _)| Folder {
            id: id.to_string(),
            path: None,
            warning: Some("Windows required".into()),
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unknown_empty_duplicate() {
        for ids in [
            vec![],
            vec!["AppData".into()],
            vec!["Documents".into(), "Documents".into()],
            vec!["documents".into()],
        ] {
            assert!(selected_ids(&ids).is_err());
        }
    }
    #[test]
    fn selection_order_independent() {
        assert_eq!(
            selected_ids(&["Pictures".into(), "Desktop".into()])
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["Desktop", "Pictures"]
        );
    }
    #[cfg(windows)]
    #[test]
    fn known_folder_inventory_has_eight_unique_ids() {
        let all = discover();
        assert_eq!(all.len(), 8);
        assert_eq!(all.iter().map(|f| &f.id).collect::<BTreeSet<_>>().len(), 8);
        assert!(all.iter().all(|f| f.path.is_some() != f.warning.is_some()));
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;
    use crate::repository::{Entry, Generation};
    fn root(name: &str) -> Entry {
        Entry {
            path: vec![name.into()],
            directory: true,
            size: 0,
            chunks: vec![],
            digest: String::new(),
            times: None,
            named_streams: vec![],
            permissions: None,
        }
    }
    fn origin() -> PersonalOrigin {
        PersonalOrigin {
            source_sid: "S-1-5-21-1-2-3-1001".into(),
            source_profile: r"C:\Users\Fixture".into(),
            folders: vec!["Desktop".into(), "Documents".into()],
        }
    }
    #[test]
    fn exact_roots_required() {
        let o = origin();
        assert!(o.validate(&[root("Desktop"), root("Documents")]).is_ok());
        for entries in [
            vec![root("Desktop")],
            vec![root("Desktop"), root("Documents"), root("Music")],
            vec![root("Desktop"), root("Desktop")],
        ] {
            assert!(o.validate(&entries).is_err());
        }
    }
    #[test]
    fn rejects_noncanonical_provenance() {
        let entries = [root("Desktop"), root("Documents")];
        let mut o = origin();
        o.folders.reverse();
        assert!(o.validate(&entries).is_err());
        let mut o = origin();
        o.source_sid = "S-1-5-18".into();
        assert!(o.validate(&entries).is_err());
        let mut o = origin();
        o.source_profile = r"C:\Users\..\Windows".into();
        assert!(o.validate(&entries).is_err());
    }
    #[test]
    fn legacy_manifest_roundtrip_has_no_origin() {
        let old = format!(
            r#"{{"id":"{}","timestamp":1,"entries":[]}}"#,
            "a".repeat(32)
        );
        let g: Generation = serde_json::from_str(&old).unwrap();
        assert!(g.personal_origin.is_none());
        assert_eq!(serde_json::to_string(&g).unwrap(), old);
    }
}
