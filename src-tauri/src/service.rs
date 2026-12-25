use crate::{
    catalog::{self, Catalog},
    organize::*,
    watcher,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};
use tempfile::NamedTempFile;

pub mod browser;
#[cfg(test)]
mod tests;

#[derive(Clone, Serialize, Deserialize)]
pub struct Folder {
    path: PathBuf,
    rules: Vec<Rule>,
    enabled: bool,
    history: Vec<Record>,
    #[serde(skip_deserializing)]
    error: Option<String>,
}

impl Folder {
    fn record(&mut self, mut records: Vec<Record>) {
        records.reverse();
        records.append(&mut self.history);
        records.truncate(200);
        self.history = records;
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Library {
    folders: Vec<Folder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    browser: Option<PathBuf>,
    #[serde(default = "Catalog::legacy")]
    catalog: Catalog,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    checked: Option<u64>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    sync_error: Option<String>,
}

impl Library {
    fn upgrade(&mut self, catalog: Catalog) -> Outcome<bool> {
        if catalog.version <= self.catalog.version {
            return Ok(false);
        }
        let additions = catalog.additions(&self.catalog)?;
        for folder in &mut self.folders {
            self.catalog.merge(&mut folder.rules, &additions);
        }
        self.catalog = catalog;
        Ok(true)
    }

    fn find(&self, path: &Path) -> Outcome<usize> {
        self.folders
            .iter()
            .position(|f| f.path == path)
            .ok_or_else(|| "未找到所选目录。".to_string())
    }
    fn add(&mut self, path: &Path) -> Outcome<()> {
        let path = fs::canonicalize(path).map_err(message)?;
        check_root(&path)?;
        if path.to_str().is_none() {
            return Err("目录名称不是有效的 Unicode。".into());
        }
        if self.find(&path).is_ok() {
            return Err("该文件夹已添加。".into());
        }
        self.folders.push(Folder {
            path,
            rules: self.catalog.rules.clone(),
            enabled: false,
            history: vec![],
            error: None,
        });
        Ok(())
    }
    fn save(&self, file: &Path) -> Outcome<()> {
        let mut tmp =
            NamedTempFile::new_in(file.parent().ok_or("配置文件路径无效")?).map_err(message)?;
        serde_json::to_writer(&mut tmp, self).map_err(message)?;
        tmp.as_file().sync_all().map_err(message)?;
        tmp.persist(file).map_err(message)?;
        Ok(())
    }
}

pub struct Service {
    file: PathBuf,
    data: Library,
    active: HashMap<PathBuf, (u64, notify::RecommendedWatcher)>,
    next: u64,
    plan: Option<(PathBuf, Preview)>,
}

impl Service {
    pub fn open(dir: &Path) -> Outcome<Self> {
        fs::create_dir_all(dir).map_err(message)?;
        let file = dir.join("folders.json");
        let mut data: Library = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| format!("配置文件读取失败 {}，{e}", file.display()))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Library::default(),
            Err(e) => return Err(message(e)),
        };
        for f in &mut data.folders {
            validate(&mut f.rules)?
        }
        validate(&mut data.catalog.rules)?;
        if data.upgrade(Catalog::default())? {
            data.save(&file)?;
        }
        Ok(Self {
            file,
            data,
            active: HashMap::new(),
            next: 0,
            plan: None,
        })
    }
    pub fn restore(&mut self, app: &AppHandle) {
        #[cfg(windows)]
        if self.data.browser.is_some() {
            // Refresh the bundled extension and native executable path after an upgrade.
            if let Err(e) = browser::register(&self.file) {
                eprintln!("浏览器连接恢复失败：{e}");
            }
        }
        for i in 0..self.data.folders.len() {
            let f = &self.data.folders[i];
            if f.enabled {
                let path = f.path.clone();
                match self.subscribe(app, &path) {
                    Ok(w) => {
                        self.active.insert(path, w);
                    }
                    Err(e) => self.data.folders[i].error = Some(e),
                }
            }
        }
    }
    fn subscribe(
        &mut self,
        app: &AppHandle,
        root: &Path,
    ) -> Outcome<(u64, notify::RecommendedWatcher)> {
        check_root(root)?;
        self.next += 1;
        let token = self.next;
        let app = app.clone();
        let path = root.to_owned();
        let w = watcher::start(root, move |events| {
            let state = app.state::<Mutex<Service>>();
            let Ok(mut svc) = state.lock() else { return };
            if svc.active.get(&path).map(|v| v.0) != Some(token) {
                return;
            }
            let Ok(i) = svc.data.find(&path) else { return };
            let result = events.and_then(|files| {
                check_root(&path)?;
                let f = &mut svc.data.folders[i];
                let items = files
                    .into_iter()
                    .filter_map(|(name, st)| classify(&path, &f.rules, &name, st))
                    .collect::<Vec<_>>();
                let moves = process_batch(&path, items, true);
                if moves.is_empty() {
                    return Ok(false);
                }
                f.record(moves);
                svc.data.save(&svc.file)?;
                Ok(true)
            });
            match result {
                Ok(false) => return,
                Err(e) => {
                    svc.active.remove(&path);
                    svc.data.folders[i].error = Some(e);
                }
                _ => (),
            }
            drop(svc);
            let _ = app.emit("library-changed", ());
        })?;
        Ok((token, w))
    }

    fn commit(&mut self, data: Library) -> Outcome<()> {
        data.save(&self.file)?;
        self.data = data;
        self.plan = None;
        Ok(())
    }

    fn preview(&mut self, path: PathBuf) -> Outcome<&Preview> {
        let i = self.data.find(&path)?;
        self.next += 1;
        let plan = scan(&path, &self.data.folders[i].rules, self.next)?;
        Ok(&self.plan.insert((path, plan)).1)
    }

    fn apply(&mut self, id: u64) -> Outcome<Report> {
        if !matches!(&self.plan,Some((_,p)) if p.id==id) {
            return Err("预览已过期，请重新预览。".into());
        }
        let (root, plan) = self.plan.take().ok_or("请先预览。")?;
        let i = self.data.find(&root)?;
        let records = process_batch(&root, plan.items, false);
        let moved = records.iter().filter(|m| m.error.is_none()).count();
        let skipped = records.len() - moved;
        self.data.folders[i].record(records);
        let warning = self.data.save(&self.file).err();
        Ok(Report {
            moved,
            skipped,
            warning,
        })
    }
}

#[derive(Serialize)]
pub struct Report {
    moved: usize,
    skipped: usize,
    warning: Option<String>,
}

async fn access<T: Send + 'static>(
    app: AppHandle,
    run: impl FnOnce(&mut Service, &AppHandle) -> Outcome<T> + Send + 'static,
) -> Outcome<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Service>>();
        let mut service = state.lock().map_err(|_| "文件服务不可用，请重启应用。")?;
        run(&mut service, &app)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
pub async fn library(app: AppHandle) -> Outcome<Library> {
    access(app, |s, _| Ok(s.data.clone())).await
}

// Fetch outside the service lock so watchers and previews keep working offline.
async fn sync_rules(app: AppHandle, automatic: bool) -> Outcome<bool> {
    static SYNC: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = SYNC.lock().await;
    if automatic && access(app.clone(), |s, _| Ok(s.data.paused)).await? {
        return Ok(false);
    }
    let result = catalog::fetch().await;
    access(app, move |s, app| {
        if automatic && s.data.paused {
            return Ok(false);
        }
        let outcome = result.and_then(|catalog| {
            let mut data = s.data.clone();
            let changed = data.upgrade(catalog)?;
            data.checked = Some(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            );
            data.sync_error = None;
            data.save(&s.file)?;
            s.data = data;
            if changed {
                s.plan = None;
            }
            Ok(changed)
        });
        s.data.sync_error = outcome.as_ref().err().cloned();
        let _ = app.emit("library-changed", ());
        outcome
    })
    .await
}

pub fn start_updates(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let hours = if sync_rules(app.clone(), true).await.is_ok() {
                24
            } else {
                1
            };
            tokio::time::sleep(Duration::from_secs(hours * 3600)).await;
        }
    });
}

#[tauri::command]
pub async fn check_rules(app: AppHandle) -> Outcome<bool> {
    sync_rules(app, false).await
}

#[tauri::command]
pub async fn set_auto_update(app: AppHandle, enabled: bool) -> Outcome<()> {
    access(app.clone(), move |s, _| {
        let mut data = s.data.clone();
        data.paused = !enabled;
        data.save(&s.file)?;
        s.data = data;
        Ok(())
    })
    .await?;
    if enabled {
        tauri::async_runtime::spawn(sync_rules(app, true));
    }
    Ok(())
}

#[tauri::command]
pub async fn available_presets(app: AppHandle, path: PathBuf) -> Outcome<Vec<Rule>> {
    access(app, move |s, _| {
        let index = s.data.find(&path)?;
        Ok(preset_changes(
            &s.data.folders[index].rules,
            &s.data.catalog.rules,
        ))
    })
    .await
}

#[tauri::command]
pub async fn list_subfolders(app: AppHandle, path: PathBuf) -> Outcome<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        // Never hold the watcher lock while enumerating a slow directory.
        let root = {
            let state = app.state::<Mutex<Service>>();
            let service = state.lock().map_err(|_| "文件服务不可用，请重启应用。")?;
            let index = service.data.find(&path)?;
            service.data.folders[index].path.clone()
        };
        subfolders(&root)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Outcome<Option<PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().file().set_title("选择要整理的文件夹");
    let Some(p) = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(message)?
    else {
        return Ok(None);
    };
    let path = p.into_path().map_err(message)?;
    access(app, move |s, _| {
        let mut data = s.data.clone();
        data.add(&path)?;
        let path = data.folders.last().map(|f| f.path.clone());
        s.commit(data)?;
        Ok(path)
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Change {
    Remove,
    Listen { enabled: bool },
    Rules { rules: Vec<Rule>, version: u32 },
    Complete { names: Vec<String>, version: u32 },
}

#[tauri::command]
pub async fn update_folder(app: AppHandle, path: PathBuf, change: Change) -> Outcome<()> {
    access(app, move |s, app| {
        let mut data = s.data.clone();
        let i = data.find(&path)?;
        match change {
            Change::Complete { version, .. } | Change::Rules { version, .. }
                if version != data.catalog.version =>
            {
                return Err("云端规则已更新，请关闭后重新编辑。".into());
            }
            Change::Complete { names, .. } => {
                complete(&mut data.folders[i].rules, &names, &data.catalog.rules);
                s.commit(data)?;
            }
            Change::Remove => {
                if data.browser.as_ref() == Some(&path) {
                    browser::unregister(&s.file)?;
                    data.browser = None;
                }
                data.folders.remove(i);
                s.commit(data)?;
                s.active.remove(&path);
            }
            Change::Rules { mut rules, .. } => {
                validate(&mut rules)?;
                data.folders[i].rules = rules;
                s.commit(data)?;
            }
            Change::Listen { enabled } => {
                let watch = if enabled {
                    Some(s.subscribe(app, &path)?)
                } else {
                    None
                };
                data.folders[i].enabled = enabled;
                data.folders[i].error = None;
                s.commit(data)?;
                if let Some(w) = watch {
                    s.active.insert(path, w);
                } else {
                    s.active.remove(&path);
                }
            }
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn preview(app: AppHandle, path: PathBuf) -> Outcome<Preview> {
    access(app, move |s, _| s.preview(path).cloned()).await
}
#[tauri::command]
pub async fn organize(app: AppHandle, id: u64) -> Outcome<Report> {
    access(app, move |s, _| s.apply(id)).await
}
