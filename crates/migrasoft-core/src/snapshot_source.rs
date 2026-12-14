//! Live source access observation for the non-elevated snapshot approval lab.
use crate::{adapter::valid_component, repository::checked_meta, snapshot_plan::Location};
use migrasoft_winfs::{
    FileIdentity, has_extra_streams, inspect, open_content, open_directory_list_guard,
};
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::Path,
};

pub(crate) type SourceCensus = BTreeMap<Vec<String>, FileIdentity>;
const MAX_ENTRIES: usize = 1024;
const MAX_DEPTH: usize = 16;
const DIRECTORY_ATTRIBUTE: u32 = 0x10;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(crate) fn observe(source: &Location) -> io::Result<SourceCensus> {
    let mut census = SourceCensus::new();
    visit(
        Path::new(&source.path),
        &mut Vec::new(),
        source.serial,
        &mut census,
    )?;
    let root = census
        .get::<[String]>(&[])
        .ok_or_else(|| invalid("Missing source root"))?;
    if root.file_index.to_string() != source.file_index
        || root.attributes & DIRECTORY_ATTRIBUTE == 0
    {
        return Err(invalid("Snapshot source root changed"));
    }
    Ok(census)
}

fn visit(
    path: &Path,
    relative: &mut Vec<String>,
    serial: u32,
    census: &mut SourceCensus,
) -> io::Result<()> {
    if census.len() >= MAX_ENTRIES || relative.len() > MAX_DEPTH {
        return Err(invalid("Snapshot source access census exceeded its bounds"));
    }
    let initial = checked_meta(path)?;
    let opened = if initial.is_dir() {
        open_directory_list_guard(path)?
    } else if initial.is_file() {
        open_content(path)?
    } else {
        return Err(invalid("Unsupported snapshot source entry"));
    };
    let metadata = opened.metadata()?;
    let (identity, streams) = inspect(&opened)?;
    if metadata.is_dir() != initial.is_dir()
        || metadata.is_file() != initial.is_file()
        || identity.volume_serial != serial
        || (metadata.is_file() && identity.links != 1)
        || has_extra_streams(&streams)
    {
        return Err(invalid(
            "Source entry changed or requires unsupported access checks",
        ));
    }
    census.insert(relative.clone(), identity);
    if metadata.is_dir() {
        let mut names = HashSet::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("Non-Unicode snapshot source name"))?;
            if !valid_component(&name) || !names.insert(name.to_uppercase()) {
                return Err(invalid("Unsafe or case-colliding snapshot source name"));
            }
            relative.push(name);
            visit(&entry.path(), relative, serial, census)?;
            relative.pop();
        }
    }
    Ok(())
}
