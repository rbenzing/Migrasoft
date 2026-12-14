//! Publish a verified subset of VS Code preferences into a fresh default profile file.
use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct CodeRestorePreview {
    pub destination: String,
    pub items: Vec<String>,
    pub omitted: usize,
    pub status: &'static str,
    pub approval: String,
}

#[cfg(any(windows, test))]
use serde_json::Value;

// Normalize only JSONC syntax. The resulting value is re-encoded from a whitelist,
// so comments, unknown keys, extension commands and original JSON never reach the IDE.
#[cfg(any(windows, test))]
fn jsonc(input: &[u8]) -> io::Result<Value> {
    let input = input.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(input);
    let mut normalized = Zeroizing::new(Vec::with_capacity(input.len()));
    let mut string = false;
    let mut escaped = false;
    let mut comma = None;
    let mut position = 0;
    while position < input.len() {
        let byte = input[position];
        position += 1;
        if string {
            normalized.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                string = false;
            }
            continue;
        }
        if byte == b'/' {
            match input.get(position) {
                Some(b'/') => {
                    while position < input.len() && !matches!(input[position], b'\n' | b'\r') {
                        position += 1;
                    }
                }
                Some(b'*') => {
                    position += 1;
                    let end = input[position..]
                        .windows(2)
                        .position(|pair| pair == b"*/")
                        .ok_or_else(|| bad("Unterminated VS Code configuration comment"))?;
                    position += end + 2;
                }
                _ => return Err(bad("Invalid slash outside a VS Code configuration string")),
            }
            normalized.push(b' ');
            continue;
        }
        if !byte.is_ascii_whitespace() {
            if matches!(byte, b'}' | b']')
                && let Some(index) = comma
            {
                normalized[index] = b' ';
            }
            comma = (byte == b',').then_some(normalized.len());
        }
        if byte == b'"' {
            string = true;
        }
        normalized.push(byte);
    }
    json(serde_json::from_slice(&normalized))
}

#[cfg(any(windows, test))]
fn supported_setting(key: &str, value: &Value) -> bool {
    match key {
        "editor.fontSize" => value.as_u64().is_some_and(|n| (8..=72).contains(&n)),
        "editor.tabSize" => value.as_u64().is_some_and(|n| (1..=16).contains(&n)),
        "editor.lineHeight" => value
            .as_u64()
            .is_some_and(|n| n == 0 || (8..=120).contains(&n)),
        "editor.insertSpaces"
        | "editor.detectIndentation"
        | "editor.minimap.enabled"
        | "editor.smoothScrolling"
        | "editor.renderControlCharacters"
        | "editor.bracketPairColorization.enabled"
        | "files.insertFinalNewline"
        | "files.trimFinalNewlines"
        | "files.trimTrailingWhitespace" => value.is_boolean(),
        "editor.wordWrap" => matches!(
            value.as_str(),
            Some("on" | "off" | "wordWrapColumn" | "bounded")
        ),
        "editor.lineNumbers" => {
            matches!(value.as_str(), Some("on" | "off" | "relative" | "interval"))
        }
        "editor.renderWhitespace" => matches!(
            value.as_str(),
            Some("none" | "boundary" | "selection" | "trailing" | "all")
        ),
        "workbench.sideBar.location" => matches!(value.as_str(), Some("left" | "right")),
        _ => false,
    }
}

#[cfg(any(windows, test))]
fn navigation_binding(value: &Value) -> Option<(&str, &str)> {
    let binding = value.as_object()?;
    if binding.len() != 2 {
        return None;
    }
    let key = binding.get("key")?.as_str()?;
    let command = binding.get("command")?.as_str()?;
    if !matches!(
        command,
        "cursorUp"
            | "cursorDown"
            | "cursorLeft"
            | "cursorRight"
            | "cursorHome"
            | "cursorEnd"
            | "cursorTop"
            | "cursorBottom"
            | "cursorPageUp"
            | "cursorPageDown"
            | "cursorWordLeft"
            | "cursorWordRight"
            | "cursorLineStart"
            | "cursorLineEnd"
    ) {
        return None;
    }
    if key.is_empty() || key.len() > 80 || key.trim() != key {
        return None;
    }
    let mut strokes = key.split(' ');
    fn stroke(key: &str) -> bool {
        let mut keys = key.split('+');
        let Some(last) = keys.next_back() else {
            return false;
        };
        let named = matches!(
            last,
            "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown"
        );
        let letter = last.len() == 1
            && last
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        let mut modifiers = BTreeSet::new();
        (named || letter)
            && keys
                .all(|key| matches!(key, "ctrl" | "alt" | "shift" | "win") && modifiers.insert(key))
            && (!letter
                || modifiers.contains("ctrl")
                || modifiers.contains("alt")
                || modifiers.contains("win"))
    }
    if !strokes.next().is_some_and(stroke)
        || strokes.next().is_some_and(|key| !stroke(key))
        || strokes.next().is_some()
    {
        return None;
    }
    Some((key, command))
}

#[cfg(any(windows, test))]
fn sanitize(name: &str, input: &[u8]) -> io::Result<(Zeroizing<Vec<u8>>, Vec<String>, usize)> {
    let raw = jsonc(input)?;
    let (filtered, items, omitted) = match name {
        "settings.json" => {
            let mut settings = raw
                .as_object()
                .ok_or_else(|| bad("Expected a VS Code settings object"))?
                .clone();
            let total = settings.len();
            settings.retain(|key, value| supported_setting(key, value));
            let items: Vec<_> = settings
                .iter()
                .map(|(key, value)| format!("{key} = {value}"))
                .collect();
            let omitted = total - items.len();
            (Value::Object(settings), items, omitted)
        }
        "keybindings.json" => {
            let rows = raw
                .as_array()
                .ok_or_else(|| bad("Expected a VS Code keybindings array"))?;
            let mut accepted = Vec::new();
            let mut items = Vec::new();
            let mut seen = BTreeSet::new();
            for row in rows {
                if let Some((key, command)) = navigation_binding(row) {
                    if !seen.insert(key) {
                        return Err(bad(
                            "Duplicate supported keybinding; review the archive manually",
                        ));
                    }
                    accepted.push(serde_json::json!({"key":key,"command":command}));
                    items.push(format!("{key} → {command}"));
                }
            }
            let omitted = rows.len() - items.len();
            (Value::Array(accepted), items, omitted)
        }
        _ => return Err(bad("Unsupported VS Code configuration file")),
    };
    let mut data = Zeroizing::new(json(serde_json::to_vec_pretty(&filtered))?);
    data.push(b'\n');
    Ok((data, items, omitted))
}

#[cfg(any(windows, test))]
type Prepared = (CodeRestorePreview, Zeroizing<Vec<u8>>);

#[cfg(any(windows, test))]
impl Repository {
    fn code_restore_plan(
        &self,
        id: &str,
        name: &str,
        directory: &Path,
        identity: &[u8],
    ) -> io::Result<Prepared> {
        if within(directory, &self.root) || within(&self.root, directory) {
            return Err(bad("VS Code profile and repository must be disjoint"));
        }
        let generation = self.generation_locked(id)?;
        if !["settings.json", "keybindings.json"].contains(&name) || generation.entries.len() > 2
            || generation.entries.iter().any(|entry| {
                !matches!(entry.path.as_slice(), [leaf] if leaf == "settings.json" || leaf == "keybindings.json")
                    || entry.directory || entry.size > 512 * 1024 || !entry.named_streams.is_empty() || entry.permissions.is_some()
            })
        {
            return Err(bad("Choose a standalone VS Code configuration generation"));
        }
        let entry = generation
            .entries
            .iter()
            .find(|entry| entry.path.as_slice() == [name])
            .ok_or_else(|| bad("The selected file is not in this generation"))?;
        let mut original = Zeroizing::new(Vec::new());
        self.stream_file(entry, &mut *original)?;
        let (data, items, omitted) = sanitize(name, &original)?;
        let destination = directory.join(name);
        let destination_text = destination
            .to_str()
            .ok_or_else(|| bad("Non-Unicode VS Code destination"))?;
        let status = if items.is_empty() {
            "no_supported_items"
        } else {
            output_status(&destination, &data)?
        };
        let binding = json(serde_json::to_vec(&(
            "VS Code default profile restore v1",
            id,
            &entry.digest,
            identity,
            destination_text,
            status,
            blake3::hash(&data).to_hex().to_string(),
        )))?;
        let approval = blake3::keyed_hash(&self.key, &binding).to_hex().to_string();
        Ok((
            CodeRestorePreview {
                destination: destination_text.into(),
                items,
                omitted,
                status,
                approval,
            },
            data,
        ))
    }

    fn code_restore_apply(
        &self,
        id: &str,
        name: &str,
        directory: &Path,
        identity: &[u8],
        approval: &str,
    ) -> io::Result<CodeRestorePreview> {
        let (mut plan, data) = self.code_restore_plan(id, name, directory, identity)?;
        if plan.approval != approval || plan.status != "ready" {
            return Err(bad(
                "The configuration or destination changed; preview again",
            ));
        }
        publish(directory, name, &data)?;
        if output_status(&directory.join(name), &data)? != "already_present" {
            return Err(bad("Could not verify the restored VS Code file"));
        }
        plan.status = "restored";
        Ok(plan)
    }
}

#[cfg(any(windows, test))]
fn output_status(path: &Path, expected: &[u8]) -> io::Result<&'static str> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok("ready"),
        Err(error) => return Err(error),
    };
    if unsafe_meta(&metadata) || !metadata.is_file() || metadata.len() != expected.len() as u64 {
        return Ok("existing_file");
    }
    #[cfg(windows)]
    let file = {
        let file = migrasoft_winfs::open_content(path)?;
        let (identity, streams) = migrasoft_winfs::inspect(&file)?;
        if identity.links != 1 || migrasoft_winfs::has_extra_streams(&streams) {
            return Ok("existing_file");
        }
        file
    };
    #[cfg(not(windows))]
    let file = File::open(path)?;
    let mut data = Zeroizing::new(Vec::new());
    file.take(expected.len() as u64 + 1)
        .read_to_end(&mut data)?;
    Ok(if data.as_slice() == expected {
        "already_present"
    } else {
        "existing_file"
    })
}

#[cfg(windows)]
struct CodeDirectory {
    path: PathBuf,
    identity: Vec<u8>,
    _guards: Vec<File>,
}

#[cfg(windows)]
fn code_directory() -> io::Result<CodeDirectory> {
    use std::path::Component;
    let token = crate::profile_identity::current()?;
    if !token.eligible {
        return Err(bad("Verified non-elevated destination profile required"));
    }
    let registered = crate::inventory::discover()
        .applications
        .into_iter()
        .any(|app| {
            app.publisher.eq_ignore_ascii_case("Microsoft Corporation")
                && matches!(
                    app.name.as_str(),
                    "Microsoft Visual Studio Code" | "Microsoft Visual Studio Code (User)"
                )
                && !app.version.trim().is_empty()
        });
    if !registered {
        return Err(bad(
            "Install and initialize stable Visual Studio Code first",
        ));
    }
    if migrasoft_winfs::vscode_running()? {
        return Err(bad(
            "Close Visual Studio Code before restoring its configuration",
        ));
    }
    let roaming = migrasoft_winfs::known_folder(0x3EB685DB_65F9_4CF6_A03A_E3EF65729F3D)?;
    if !crate::profile_map::valid_profile_path(&roaming) || !migrasoft_winfs::local_drive(&roaming)
    {
        return Err(bad("Ordinary local roaming application data required"));
    }
    let profile = existing_dir(Path::new(&token.token_profile))?;
    let directory = existing_dir(&Path::new(&roaming).join("Code").join("User"))?;
    if !within(&directory, &profile) || directory == profile {
        return Err(bad(
            "VS Code profile is redirected outside the signed-in user's profile",
        ));
    }
    let mut guards = Vec::new();
    let mut ancestor = PathBuf::new();
    for component in directory.components() {
        match component {
            Component::Prefix(_) => ancestor.push(component.as_os_str()),
            Component::RootDir | Component::Normal(_) => {
                ancestor.push(component.as_os_str());
                guards.push(migrasoft_winfs::open_directory_guard(&ancestor)?);
            }
            _ => return Err(bad("Unsafe VS Code directory component")),
        }
    }
    let held = guards
        .last()
        .ok_or_else(|| bad("Missing VS Code directory handle"))?;
    let volume = migrasoft_winfs::volume::directory_volume(held)?;
    let observed = migrasoft_winfs::inspect(held)?.0;
    if !matches!(volume.drive_type, 2 | 3) || volume.serial != observed.volume_serial {
        return Err(bad(
            "Could not verify the VS Code profile on a local volume",
        ));
    }
    let binding = json(serde_json::to_vec(&(
        token.sid,
        volume.guid_root,
        observed.volume_serial,
        observed.file_index,
    )))?;
    Ok(CodeDirectory {
        path: directory,
        identity: binding,
        _guards: guards,
    })
}

#[cfg(windows)]
impl Repository {
    pub fn preview_vscode_restore(&self, id: &str, name: &str) -> io::Result<CodeRestorePreview> {
        let _reader = Reader::acquire(&self.root)?;
        let directory = code_directory()?;
        Ok(self
            .code_restore_plan(id, name, &directory.path, &directory.identity)?
            .0)
    }

    pub fn apply_vscode_restore(
        &self,
        id: &str,
        name: &str,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<CodeRestorePreview> {
        if !confirmed {
            return Err(bad("Explicit VS Code restore approval required"));
        }
        let _reader = Reader::acquire(&self.root)?;
        let directory = code_directory()?;
        self.code_restore_apply(id, name, &directory.path, &directory.identity, approval)
    }
}

#[cfg(not(windows))]
impl Repository {
    pub fn preview_vscode_restore(&self, _: &str, _: &str) -> io::Result<CodeRestorePreview> {
        Err(bad(
            "Windows is required to restore into the current VS Code profile",
        ))
    }
    pub fn apply_vscode_restore(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: bool,
    ) -> io::Result<CodeRestorePreview> {
        Err(bad(
            "Windows is required to restore into the current VS Code profile",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_jsonc_and_preserves_only_allowlisted_settings() {
        let input = br#"{
            // Allow comments and trailing commas but never transfer a shell.
            "editor.fontSize": 16,
            "editor.tabSize": 400,
            "terminal.integrated.defaultProfile.windows": "cmd // literal",
            "editor.wordWrap": "on",
            /* skip */ "security.workspace.trust.enabled": false,
        }"#;
        let (filtered, items, omitted) = sanitize("settings.json", input).unwrap();
        assert_eq!(items, ["editor.fontSize = 16", "editor.wordWrap = \"on\""]);
        assert_eq!(omitted, 3);
        let restored: Value = serde_json::from_slice(&filtered).unwrap();
        assert_eq!(
            restored,
            serde_json::json!({"editor.fontSize":16,"editor.wordWrap":"on"})
        );
        assert!(sanitize("settings.json", b"{/* incomplete").is_err());
    }

    #[test]
    fn filters_shortcuts_to_argument_free_navigation() {
        let (_, items, omitted) = sanitize(
            "keybindings.json",
            br#"[
            {"key":"ctrl+up","command":"cursorUp"},
            {"key":"ctrl+k ctrl+d","command":"cursorDown"},
            {"key":"ctrl+f","command":"workbench.action.tasks.runTask"},
            {"key":"alt+up","command":"cursorUp","args":{"text":"unexpected"}},
            {"key":"a","command":"cursorLeft"},
            {"key":"ctrl+ctrl+up","command":"cursorUp"},
        ]"#,
        )
        .unwrap();
        assert_eq!(items, ["ctrl+up → cursorUp", "ctrl+k ctrl+d → cursorDown"]);
        assert_eq!(omitted, 4);
    }

    #[test]
    fn recovery_requires_unchanged_destination_and_never_overwrites() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("destination");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(
            source.join("settings.json"),
            br#"{"editor.tabSize":2,"terminal.integrated.env.windows":{}}"#,
        )
        .unwrap();
        let (repo, _) =
            Repository::create(&temp.path().join("repo"), b"profile test fixture", false).unwrap();
        let id = repo
            .backup_vscode(&source, &["settings.json".into()], true)
            .unwrap()
            .generation
            .id;
        let plan = repo
            .code_restore_plan(&id, "settings.json", &destination, b"account A")
            .unwrap()
            .0;
        assert_eq!(plan.status, "ready");
        assert!(
            repo.code_restore_apply(
                &id,
                "settings.json",
                &destination,
                b"account B",
                &plan.approval
            )
            .is_err()
        );
        let target = destination.join("settings.json");
        fs::write(&target, b"{\"other\":\"keep\"}").unwrap();
        assert!(
            repo.code_restore_apply(
                &id,
                "settings.json",
                &destination,
                b"account A",
                &plan.approval
            )
            .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"{\"other\":\"keep\"}");
        fs::remove_file(&target).unwrap();
        let applied = repo
            .code_restore_apply(
                &id,
                "settings.json",
                &destination,
                b"account A",
                &plan.approval,
            )
            .unwrap();
        assert_eq!(applied.status, "restored");
        assert_eq!(
            repo.code_restore_plan(&id, "settings.json", &destination, b"account A")
                .unwrap()
                .0
                .status,
            "already_present"
        );
        let contents: Value = serde_json::from_slice(&fs::read(target).unwrap()).unwrap();
        assert_eq!(contents, serde_json::json!({"editor.tabSize":2}));
    }
}
