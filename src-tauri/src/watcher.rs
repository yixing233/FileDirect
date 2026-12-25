use crate::organize::{message, ready, stamp, Outcome, Stamp};
use notify::{
    event::{ModifyKind, RenameMode},
    EventKind, RecommendedWatcher, RecursiveMode, Watcher,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_millis(1400);
const TICK: Duration = Duration::from_millis(350);

struct Pending {
    changed: Instant,
    stamp: Option<Stamp>,
    attempts: u16,
}

pub fn start(
    root: &Path,
    mut deliver: impl FnMut(Outcome<Vec<(String, Stamp)>>) + Send + 'static,
) -> Outcome<RecommendedWatcher> {
    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event| {
        let _ = tx.send(event);
    })
    .map_err(message)?;
    watcher
        .watch(root, RecursiveMode::NonRecursive)
        .map_err(message)?;
    let root = root.to_owned();
    std::thread::Builder::new()
        .name("filedirect-watch".into())
        .spawn(move || {
            let mut pending: HashMap<PathBuf, Pending> = HashMap::new();
            let mut next = Instant::now() + TICK;
            loop {
                match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                    Ok(Ok(event)) => {
                        if event.need_rescan() {
                            deliver(Err("文件变化过多，请重新预览目录并开启监听。".into()));
                            break;
                        }
                        // Existing files must not enter the queue on write-only notifications.
                        if let Some(path) = event
                            .paths
                            .last()
                            .filter(|p| p.parent() == Some(root.as_path()))
                        {
                            match event.kind {
                                EventKind::Create(_)
                                | EventKind::Modify(ModifyKind::Name(
                                    RenameMode::To | RenameMode::Both | RenameMode::Any,
                                )) => {
                                    pending.insert(
                                        path.clone(),
                                        Pending {
                                            changed: Instant::now(),
                                            stamp: stamp(path).ok().flatten(),
                                            attempts: 0,
                                        },
                                    );
                                }
                                EventKind::Remove(_)
                                | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                                    pending.remove(path);
                                }
                                EventKind::Modify(_) => {
                                    if let Some(p) = pending.get_mut(path) {
                                        p.changed = Instant::now();
                                        p.attempts = 0;
                                    }
                                }
                                _ => (),
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        deliver(Err(message(e)));
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => (),
                }
                if Instant::now() < next {
                    continue;
                }
                next = Instant::now() + TICK;
                let mut batch = vec![];
                pending.retain(|path, p| {
                    if p.changed.elapsed() < QUIET {
                        return true;
                    }
                    let st = match stamp(path) {
                        Ok(Some(st)) => st,
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound && p.attempts < 180 => {
                            p.attempts += 1;
                            return true;
                        }
                        _ => return false,
                    };
                    if p.stamp.as_ref() != Some(&st) {
                        p.stamp = Some(st);
                        p.changed = Instant::now();
                        p.attempts = 0;
                        return true;
                    }
                    if !ready(path) && p.attempts < 180 {
                        p.attempts += 1;
                        return true;
                    }
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        batch.push((name.to_owned(), st))
                    }
                    false
                });
                if !batch.is_empty() {
                    deliver(Ok(batch))
                }
            }
        })
        .map_err(message)?;
    Ok(watcher)
}
