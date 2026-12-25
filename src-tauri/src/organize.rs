use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub type Outcome<T> = Result<T, String>;
pub fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub extensions: Vec<String>,
    pub dest: String,
    pub enabled: bool,
}

// Preview and apply the same changes, including destination-only upgrades.
pub fn preset_changes(rules: &[Rule], catalog: &[Rule]) -> Vec<Rule> {
    // Disabled rules also own their extensions.
    let used = rules
        .iter()
        .flat_map(|r| &r.extensions)
        .collect::<std::collections::HashSet<_>>();
    let mut changes = Vec::new();
    for mut preset in catalog.iter().cloned() {
        preset.extensions.retain(|ext| !used.contains(ext));
        let mut change_dest = false;
        if let Some(current) = rules.iter().find(|r| r.name == preset.name) {
            preset.enabled = current.enabled;
            change_dest = matches!(
                (current.name.as_str(), current.dest.as_str()),
                ("图片", "图片")
                    | ("文档", "文档")
                    | ("压缩包", "压缩包")
                    | ("视频", "视频" | "Media")
                    | ("音频", "音乐" | "音频" | "Media")
            );
            if !change_dest {
                preset.dest.clone_from(&current.dest);
            }
        }
        if change_dest || !preset.extensions.is_empty() {
            changes.push(preset);
        }
    }
    changes
}

pub fn complete(rules: &mut Vec<Rule>, names: &[String], catalog: &[Rule]) {
    for preset in preset_changes(rules, catalog)
        .into_iter()
        .filter(|p| names.contains(&p.name))
    {
        if let Some(existing) = rules.iter_mut().find(|r| r.name == preset.name) {
            existing.dest = preset.dest;
            existing.extensions.extend(preset.extensions);
        } else {
            rules.push(preset);
        }
    }
}

fn valid_folder(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !s.is_empty()
        && s.trim() == s
        && !s.ends_with('.')
        && s.encode_utf16().count() <= 255
        && !s
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(
            base.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(p)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        })
}

pub fn validate(rules: &mut [Rule]) -> Outcome<()> {
    for rule in rules {
        rule.name = rule.name.trim().to_owned();
        if rule.name.is_empty() || rule.name.chars().count() > 40 {
            return Err("请填写 1 到 40 个字的文件类型。".into());
        }
        if !valid_folder(&rule.dest) {
            return Err("请输入有效的子文件夹名称，不能包含路径或保留名称。".into());
        }
        if rule.extensions.is_empty() {
            return Err("请填写至少一个文件后缀。".into());
        }
        let mut seen = std::collections::HashSet::new();
        for ext in &mut rule.extensions {
            *ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
            if ext.is_empty()
                || ext.len() > 40
                || !ext
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+'))
            {
                return Err("后缀支持字母、数字、加号、下划线和短横线，例如 jpg、7z。".into());
            }
        }
        rule.extensions.retain(|e| seen.insert(e.clone()));
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Record {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renamed: Option<String>,
    pub dest: String,
    pub time: u64,
    pub automatic: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    len: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

#[derive(Clone, Serialize, Debug)]
pub struct Item {
    pub name: String,
    pub renamed: Option<String>,
    pub dest: String,
    pub error: Option<String>,
    #[serde(skip)]
    stamp: Stamp,
}

#[derive(Clone, Serialize)]
pub struct Preview {
    pub id: u64,
    pub items: Vec<Item>,
    pub unmatched: usize,
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

pub fn check_root(root: &Path) -> Outcome<()> {
    let meta = fs::symlink_metadata(root).map_err(message)?;
    if linked(&meta) || !meta.is_dir() || fs::canonicalize(root).map_err(message)? != root {
        return Err("目录路径已变化，请移除后重新添加。".into());
    }
    Ok(())
}

pub fn subfolders(root: &Path) -> Outcome<Vec<String>> {
    check_root(root)?;
    let mut names = Vec::new();
    for entry in fs::read_dir(root).map_err(message)? {
        let entry = entry.map_err(message)?;
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(message(e)),
        };
        if !meta.is_dir() || linked(&meta) {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            if valid_folder(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

pub fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || linked(&meta) {
        return Ok(None);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x6 != 0 {
            return Ok(None);
        }
    }
    Ok(Some(Stamp {
        len: meta.len(),
        modified: meta.modified()?,
        created: meta.created().ok(),
    }))
}

fn check_destination(root: &Path, dest: &str) -> Outcome<()> {
    if !valid_folder(dest) {
        return Err("无效的目标子文件夹。".into());
    }
    let dir = root.join(dest);
    match fs::symlink_metadata(&dir) {
        Ok(m) if linked(&m) || !m.is_dir() => return Err("目标不是普通文件夹".into()),
        Ok(_) => (),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(message(e)),
    }
    Ok(())
}

fn occupied(path: &Path) -> Outcome<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(message(e)),
    }
}

fn numbered(name: &str, number: u32) -> String {
    let (stem, ext) = name
        .rsplit_once('.')
        .expect("classified files have an extension");
    // Keep compound archive extensions intact, including their original case.
    let split = if stem.to_ascii_lowercase().ends_with(".tar")
        && matches!(
            ext.to_ascii_lowercase().as_str(),
            "gz" | "xz" | "bz2" | "zst" | "lz" | "lzma"
        ) {
        stem.len() - 4
    } else {
        stem.len()
    };
    let suffix = format!("-{number}{}", &name[split..]);
    let mut stem = &name[..split];
    // NTFS limits a single component to 255 UTF-16 code units.
    let mut length = stem.encode_utf16().count() + suffix.encode_utf16().count();
    while length > 255 {
        let Some(last) = stem.chars().next_back() else {
            break;
        };
        length -= last.len_utf16();
        stem = &stem[..stem.len() - last.len_utf8()];
    }
    format!("{stem}{suffix}")
}

type Reserved = HashSet<(String, String)>;

impl Item {
    fn target(&self) -> &str {
        self.renamed.as_deref().unwrap_or(&self.name)
    }

    fn key(&self, name: &str) -> (String, String) {
        (self.dest.to_uppercase(), name.to_uppercase())
    }

    fn alternatives<'a>(&'a self, reserved: &'a Reserved) -> impl Iterator<Item = String> + 'a {
        (1..=u32::MAX)
            .map(|n| numbered(&self.name, n))
            .filter(move |name| !reserved.contains(&self.key(name)))
    }

    fn preview_name(&self, root: &Path, reserved: &Reserved) -> Outcome<Option<String>> {
        let dir = root.join(&self.dest);
        if !occupied(&dir.join(&self.name))? {
            return Ok(None);
        }
        for name in self.alternatives(reserved) {
            if !occupied(&dir.join(&name))? {
                return Ok(Some(name));
            }
        }
        Err("没有可用的文件编号".into())
    }
}

fn matching_dest<'a>(rules: &'a [Rule], name: &str) -> Option<&'a str> {
    let path = Path::new(name);
    if path.file_name()?.to_str()? != name || name.starts_with(['.', '~']) {
        return None;
    }
    let ext = path.extension()?.to_str()?;
    if ["crdownload", "part", "tmp", "download", "opdownload"]
        .iter()
        .any(|s| ext.eq_ignore_ascii_case(s))
    {
        return None;
    }
    rules
        .iter()
        .find(|r| r.enabled && r.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
        .map(|r| r.dest.as_str())
}

#[cfg(windows)]
pub fn download_path(root: &Path, rules: &[Rule], name: &str) -> Outcome<Option<String>> {
    let Some(dest) = matching_dest(rules, name).filter(|_| valid_folder(name)) else {
        return Ok(None);
    };
    check_root(root)?;
    check_destination(root, dest)?;
    let dir = root.join(dest);
    let candidates = std::iter::once(name.to_owned()).chain((1..=10000).map(|n| numbered(name, n)));
    for candidate in candidates {
        if !occupied(&dir.join(&candidate))? {
            return Ok(Some(format!("{dest}/{candidate}")));
        }
    }
    Err("没有可用的文件编号".into())
}

pub fn classify(root: &Path, rules: &[Rule], name: &str, stamp: Stamp) -> Option<Item> {
    let dest = matching_dest(rules, name)?;
    Some(Item {
        name: name.into(),
        renamed: None,
        dest: dest.to_owned(),
        error: check_destination(root, dest).err(),
        stamp,
    })
}

pub fn scan(root: &Path, rules: &[Rule], id: u64) -> Outcome<Preview> {
    check_root(root)?;
    let mut result = Preview {
        id,
        items: vec![],
        unmatched: 0,
    };
    for entry in fs::read_dir(root).map_err(message)? {
        let entry = entry.map_err(message)?;
        let st = match stamp(&entry.path()) {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(message(e)),
        };
        let Some(name) = entry.file_name().to_str().map(String::from) else {
            continue;
        };
        if let Some(item) = classify(root, rules, &name, st) {
            result.items.push(item)
        } else {
            result.unmatched += 1
        }
    }
    result.items.sort_by(|a, b| a.name.cmp(&b.name));
    // Reserve original names first so a duplicate never takes another
    // incoming file's name (e.g. report.pdf alongside report-1.pdf).
    let mut reserved: Reserved = result.items.iter().map(|i| i.key(&i.name)).collect();
    for item in &mut result.items {
        if item.error.is_none() {
            match item.preview_name(root, &reserved) {
                Ok(Some(name)) => {
                    reserved.insert(item.key(&name));
                    item.renamed = Some(name);
                }
                Ok(None) => (),
                Err(e) => item.error = Some(e),
            }
        }
    }
    Ok(result)
}

#[cfg(windows)]
pub fn ready(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .is_ok()
}
#[cfg(not(windows))]
pub fn ready(path: &Path) -> bool {
    path.is_file()
}

// A target appearing between preview and execution must never be replaced.
#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (a, b) = (wide(from), wide(to));
    // SAFETY: both buffers are NUL-terminated and live through the synchronous call.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

fn execute(root: &Path, item: &Item, reserved: &Reserved) -> Outcome<Option<String>> {
    if let Some(reason) = &item.error {
        return Err(reason.clone());
    }
    check_root(root)?;
    let src = root.join(&item.name);
    if stamp(&src).map_err(message)?.as_ref() != Some(&item.stamp) {
        return Err("文件已变化，请重新预览".into());
    }
    if !ready(&src) {
        return Err("文件正被使用或无法访问".into());
    }
    let dir = root.join(&item.dest);
    check_destination(root, &item.dest)?;
    match fs::create_dir(&dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(message(e)),
        _ => (),
    }
    check_destination(root, &item.dest)?;
    let candidates = std::iter::once(item.target().to_owned()).chain(item.alternatives(reserved));
    for name in candidates {
        let target = dir.join(&name);
        if occupied(&target)? {
            continue;
        }
        match move_new(&src, &target) {
            Ok(()) => return Ok((name != item.name).then_some(name)),
            // Another writer may claim a free name between the check and move.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(message(e)),
        }
    }
    Err("没有可用的文件编号".into())
}

pub fn process_batch(root: &Path, items: Vec<Item>, automatic: bool) -> Vec<Record> {
    let reserved = items.iter().map(|i| i.key(i.target())).collect();
    items
        .into_iter()
        .map(|item| {
            let (renamed, error) = match execute(root, &item, &reserved) {
                Ok(name) => (name, None),
                Err(reason) => (None, Some(reason)),
            };
            Record {
                name: item.name,
                renamed,
                dest: item.dest,
                error,
                automatic,
                time: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            }
        })
        .collect()
}
