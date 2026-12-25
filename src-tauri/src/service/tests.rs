use super::*;
use std::{sync::mpsc, time::Duration};
use tempfile::{tempdir, TempDir};

fn defaults() -> Vec<Rule> {
    Catalog::default().rules
}

#[test]
fn legacy_installers_added_once_without_stealing_extensions() {
    let (tmp, service, _) = fixture();
    let mut rules = Catalog::legacy().rules;
    assert!(!rules[5].extensions.iter().any(|ext| ext == "json"));
    rules[0].extensions.push("exe".into());
    rules[0].enabled = false;
    let mut folders = service.data.folders;
    folders[0].rules = rules;
    let data = serde_json::json!({"folders": folders});
    fs::write(&service.file, data.to_string()).unwrap();
    let config = tmp.path().join("config");
    let mut upgraded = Service::open(&config).unwrap();
    let rules = &mut upgraded.data.folders[0].rules;
    assert_eq!(rules.len(), 7);
    assert_eq!(rules[6].dest, "Installers");
    for ext in ["json", "magpie-backup"] {
        assert!(rules[5].extensions.iter().any(|e| e == ext));
    }
    assert!(!rules[6].extensions.iter().any(|e| e == "exe"));
    rules.pop();
    upgraded.data.save(&service.file).unwrap();
    assert_eq!(
        Service::open(&config).unwrap().data.folders[0].rules.len(),
        6
    );
}

#[test]
fn cloud_update_preserves_local_edits_and_survives_offline_restart() {
    let (tmp, mut service, _) = fixture();
    let data = &mut service.data;
    let mut remote = data.catalog.clone();
    remote.version += 1;
    remote.rules[0]
        .extensions
        .extend(["fresh".into(), "claimed".into()]);
    remote.rules[1].extensions.push("another".into());
    remote.rules.push(Rule {
        name: "新类型".into(),
        extensions: vec!["brandnew".into()],
        dest: "Other".into(),
        enabled: true,
    });
    let local = &mut data.folders[0].rules;
    local[0].enabled = false;
    local[0].dest = "个人照片".into();
    local[0].extensions.remove(0);
    local.remove(1);
    local[1].extensions.push("claimed".into());
    assert!(data.upgrade(remote.clone()).unwrap());
    let local = &data.folders[0].rules;
    assert_eq!(local[0].dest, "个人照片");
    assert!(!local[0].enabled);
    assert!(local[0].extensions.iter().any(|e| e == "fresh"));
    assert!(!local[0]
        .extensions
        .iter()
        .any(|e| e == "png" || e == "claimed"));
    assert!(local.iter().all(|r| r.name != "文档"));
    assert_eq!(local.last().unwrap().dest, "Other");
    assert!(!data.upgrade(remote.clone()).unwrap());
    assert!(!data.upgrade(Catalog::default()).unwrap());
    let mut incomplete = remote.clone();
    incomplete.version += 1;
    incomplete.rules.pop();
    assert!(data.upgrade(incomplete).is_err());
    data.paused = true;
    data.save(&service.file).unwrap();
    let mut reopened = Service::open(&tmp.path().join("config")).unwrap();
    assert!(reopened.data.paused);
    assert_eq!(reopened.data.catalog.version, remote.version);
    let next = tmp.path().join("new");
    fs::create_dir(&next).unwrap();
    reopened.data.add(&next).unwrap();
    assert_eq!(reopened.data.folders[1].rules, remote.rules);
}

#[test]
fn presets_are_valid_unique_and_cover_common_downloads() {
    let mut rules = defaults();
    validate(&mut rules).unwrap();
    assert_eq!(rules, defaults());
    let mut seen = std::collections::HashSet::new();
    for rule in &rules {
        for ext in &rule.extensions {
            assert!(seen.insert(ext), "duplicate extension {ext}")
        }
    }
    let (_dir, _, root) = fixture();
    assert_eq!(rules.len(), 7);
    assert!(seen.len() >= 300);
    for (file, dest) in [
        ("table.XLSX", "Documents"),
        ("slide.pptx", "Documents"),
        ("file.tar.gz", "Archives"),
        ("archive.TZST", "Archives"),
        ("novel.epub", "Documents"),
        ("page.psd", "Images"),
        ("video.M2TS", "Video"),
        ("photo.CR3", "Images"),
        ("audio.opus", "Audio"),
        ("image.avif", "Images"),
        ("demo.mp4", "Video"),
        ("song.mp3", "Audio"),
        ("main.CPP", "Code"),
        ("app.TS", "Code"),
        ("app.tsx", "Code"),
        ("main.rs", "Code"),
        ("script.py", "Code"),
        ("setup.ps1", "Code"),
        ("config.JSON", "Code"),
        ("export.magpie-backup", "Code"),
        ("setup.EXE", "Installers"),
        ("update.msi", "Installers"),
        ("package.MSIX", "Installers"),
        ("mobile.apk", "Installers"),
    ] {
        fs::write(root.join(file), "sample").unwrap();
        let st = stamp(&root.join(file)).unwrap().unwrap();
        assert_eq!(classify(&root, &rules, file, st).unwrap().dest, dest)
    }
}

#[test]
fn completion_is_opt_in_and_keeps_custom_targets_priority_and_disabled_rules() {
    let mut rules = vec![
        Rule {
            name: "工作".into(),
            extensions: vec!["txt".into(), "csv".into()],
            dest: "收件箱".into(),
            enabled: false,
        },
        Rule {
            name: "文档".into(),
            extensions: vec!["pdf".into(), "xlsx".into()],
            dest: "归档".into(),
            enabled: false,
        },
    ];
    let original = rules.clone();
    let names = ["文档".into(), "视频".into()];
    complete(&mut rules, &names, &defaults());
    assert_eq!(rules.len(), 3);
    assert_eq!(rules[0], original[0]);
    assert!(!rules[1].enabled);
    assert_eq!(rules[1].dest, "归档");
    assert!(rules[1].extensions.contains(&"docx".to_owned()));
    assert!(!rules[1].extensions.contains(&"txt".to_owned()));
    assert_eq!(rules[2].name, "视频");
    assert!(!rules[1].extensions.iter().any(|x| x == "csv"));
    assert_eq!(
        rules[1]
            .extensions
            .iter()
            .filter(|x| x.as_str() == "xlsx")
            .count(),
        1
    );
    let merged = rules.clone();
    complete(&mut rules, &names, &defaults());
    assert_eq!(merged, rules);
}

#[test]
fn upgrade_shared_media_only_when_selected_and_preserve_claimed_code_extensions() {
    let mut rules = defaults();
    rules.remove(5);
    rules[0].dest = "图片".into();
    rules[1].dest = "我的文档".into();
    rules[1].extensions.push("py".into());
    rules[3].dest = "Media".into();
    rules[4].dest = "Media".into();
    rules[4].enabled = false;
    let changes = preset_changes(&rules, &defaults());
    assert_eq!(changes.len(), 4);
    assert!(changes[1].extensions.is_empty());
    assert_eq!(changes[1].dest, "Video");
    assert_eq!(changes[2].dest, "Audio");
    assert!(!changes[2].enabled);

    complete(&mut rules, &["视频".into(), "代码".into()], &defaults());
    assert_eq!(rules[0].dest, "图片");
    assert_eq!(rules[3].dest, "Video");
    assert_eq!(rules[4].dest, "Media");
    assert_eq!(rules[6].dest, "Code");
    assert!(!rules[6].extensions.iter().any(|ext| ext == "py"));

    complete(&mut rules, &["图片".into(), "音频".into()], &defaults());
    assert_eq!(rules[0].dest, "Images");
    assert_eq!(rules[1].dest, "我的文档");
    assert_eq!(rules[4].dest, "Audio");
    assert!(!rules[4].enabled);
    assert!(preset_changes(&rules, &defaults()).is_empty());
}

fn fixture() -> (TempDir, Service, PathBuf) {
    let tmp = tempdir().unwrap();
    let inbox = tmp.path().join("下载");
    fs::create_dir(&inbox).unwrap();
    let mut service = Service::open(&tmp.path().join("config")).unwrap();
    let mut data = Library::default();
    data.add(&inbox).unwrap();
    let root = data.folders[0].path.clone();
    service.commit(data).unwrap();
    (tmp, service, root)
}

#[test]
fn existing_destinations_are_immediate_directories_and_work_for_moves() {
    let (_dir, mut s, root) = fixture();
    assert!(subfolders(&root).unwrap().is_empty());
    let dest = root.join("项目 A & B");
    fs::create_dir_all(dest.join("下级目录")).unwrap();
    fs::write(root.join("sample.pdf"), "test").unwrap();
    let choices = subfolders(&root).unwrap();
    assert_eq!(choices, ["项目 A & B"]);
    let mut data = s.data.clone();
    data.folders[0].rules[1].dest = choices[0].clone();
    validate(&mut data.folders[0].rules).unwrap();
    s.commit(data).unwrap();
    let id = s.preview(root.clone()).unwrap().id;
    assert_eq!(s.apply(id).unwrap().moved, 1);
    assert_eq!(fs::read(dest.join("sample.pdf")).unwrap(), b"test");
    assert!(!root.join("Documents").exists());
}

#[test]
fn preview_is_read_only_and_execution_is_limited_to_that_snapshot() {
    let (_dir, mut s, root) = fixture();
    fs::write(root.join("文稿.PdF"), "pdf").unwrap();
    fs::write(root.join("other.foo"), "keep").unwrap();
    fs::write(root.join("~$report.docx"), "temp").unwrap();
    fs::create_dir(root.join("nested")).unwrap();
    fs::write(root.join("nested/photo.jpg"), "nested").unwrap();
    let plan = s.preview(root.clone()).unwrap();
    assert_eq!(plan.items.len(), 1);
    let id = plan.id;
    assert!(!root.join("Documents").exists());
    fs::write(root.join("after.pdf"), "new").unwrap();
    let report = s.apply(id).unwrap();
    assert_eq!((report.moved, report.skipped), (1, 0));
    assert_eq!(
        fs::read(root.join("Documents").join("文稿.PdF")).unwrap(),
        b"pdf"
    );
    for p in [
        "other.foo",
        "~$report.docx",
        "after.pdf",
        "nested/photo.jpg",
    ] {
        assert!(root.join(p).exists())
    }
    assert!(s.apply(id).is_err());
}

#[test]
fn collisions_are_numbered_even_after_preview_but_stale_files_stay_put() {
    let (_dir, mut s, root) = fixture();
    let dest = root.join("Documents");
    fs::create_dir(&dest).unwrap();
    for name in ["a.pdf", "b.pdf", "c.pdf"] {
        fs::write(root.join(name), "source").unwrap()
    }
    fs::write(dest.join("a.pdf"), "old").unwrap();
    let plan = s.preview(root.clone()).unwrap();
    assert_eq!(plan.items[0].renamed.as_deref(), Some("a-1.pdf"));
    assert!(plan.items.iter().all(|item| item.error.is_none()));
    let id = plan.id;
    fs::write(dest.join("a-1.pdf"), "late").unwrap();
    fs::write(dest.join("b.pdf"), "raced").unwrap();
    fs::write(root.join("c.pdf"), "changed").unwrap();
    let report = s.apply(id).unwrap();
    assert_eq!((report.moved, report.skipped), (2, 1));
    assert_eq!(fs::read(dest.join("a.pdf")).unwrap(), b"old");
    assert_eq!(fs::read(dest.join("a-1.pdf")).unwrap(), b"late");
    assert_eq!(fs::read(dest.join("a-2.pdf")).unwrap(), b"source");
    assert_eq!(fs::read(dest.join("b.pdf")).unwrap(), b"raced");
    assert_eq!(fs::read(dest.join("b-1.pdf")).unwrap(), b"source");
    assert!(root.join("c.pdf").exists());
    let history = &s.data.folders[0].history;
    assert_eq!(history[2].name, "a.pdf");
    assert_eq!(history[2].renamed.as_deref(), Some("a-2.pdf"));
    assert_eq!(history[1].renamed.as_deref(), Some("b-1.pdf"));
    assert!(history[0].error.is_some() && history[0].renamed.is_none());
}

#[test]
fn preview_reserves_batch_names_and_uses_first_gap_in_compound_archives() {
    let (dir, mut s, root) = fixture();
    let dest = root.join("Archives");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("报告.v2.tar.GZ"), "existing").unwrap();
    fs::create_dir(dest.join("报告.v2-2.tar.GZ")).unwrap();
    fs::write(dest.join("报告.v2-4.tar.GZ"), "keep").unwrap();
    fs::write(root.join("报告.v2.tar.GZ"), "new").unwrap();
    fs::write(root.join("报告.v2-1.tar.GZ"), "numbered").unwrap();
    let plan = s.preview(root.clone()).unwrap();
    let item = plan
        .items
        .iter()
        .find(|i| i.name == "报告.v2.tar.GZ")
        .unwrap();
    assert_eq!(item.renamed.as_deref(), Some("报告.v2-3.tar.GZ"));
    assert!(!dest.join("报告.v2-3.tar.GZ").exists());
    let id = plan.id;
    assert_eq!(s.apply(id).unwrap().moved, 2);
    assert_eq!(fs::read(dest.join("报告.v2-3.tar.GZ")).unwrap(), b"new");
    assert_eq!(
        fs::read(dest.join("报告.v2-1.tar.GZ")).unwrap(),
        b"numbered"
    );
    let restored = Service::open(&dir.path().join("config")).unwrap();
    let history = &restored.data.folders[0].history;
    assert!(history
        .iter()
        .any(|r| r.renamed.as_deref() == Some("报告.v2-3.tar.GZ")));
    assert!(history.iter().any(|r| r.renamed.is_none()));
}

#[test]
fn only_registered_directories_and_valid_components_are_accepted() {
    let (dir, mut s, root) = fixture();
    assert!(s.preview(dir.path().to_owned()).is_err());
    assert!(s.data.add(&root).is_err());
    let mut rules = defaults();
    for bad in [
        "",
        ".",
        "..",
        "C:escape",
        "../escape",
        r"a\b",
        "a/b",
        "COM1",
        "nul.txt",
        "bad.",
        "name ",
    ] {
        rules[0].dest = bad.into();
        assert!(validate(&mut rules).is_err(), "{bad}");
    }
}
#[test]
fn first_enabled_rule_wins_and_settings_survive_restart() {
    let (dir, mut s, root) = fixture();
    let mut data = s.data.clone();
    let f = &mut data.folders[0];
    assert!(!f.enabled);
    f.rules[0].extensions = vec![".PDF".into(), "pdf".into()];
    validate(&mut f.rules).unwrap();
    assert_eq!(f.rules[0].extensions, ["pdf"]);
    fs::write(root.join("x.pdf"), "x").unwrap();
    assert_eq!(scan(&root, &f.rules, 1).unwrap().items[0].dest, "Images");
    f.rules[0].enabled = false;
    f.enabled = true;
    s.commit(data).unwrap();
    let id = s.preview(root.clone()).unwrap().id;
    s.apply(id).unwrap();
    let restored = Service::open(&dir.path().join("config")).unwrap();
    let saved = &restored.data.folders[0];
    assert!(saved.enabled && !saved.rules[0].enabled);
    assert_eq!(saved.history[0].dest, "Documents");
    assert!(root.join("Documents").join("x.pdf").exists());
}
#[test]
fn rule_changes_invalidate_the_pending_plan() {
    let (_dir, mut s, root) = fixture();
    fs::write(root.join("a.txt"), "hello").unwrap();
    let id = s.preview(root.clone()).unwrap().id;
    let mut updated = s.data.clone();
    updated.folders[0].rules.clear();
    s.commit(updated).unwrap();
    assert!(s.apply(id).is_err());
    assert!(root.join("a.txt").exists())
}
#[test]
fn native_watcher_only_moves_new_and_completed_files() {
    let (_dir, _s, root) = fixture();
    fs::write(root.join("existing.txt"), "old").unwrap();
    fs::create_dir(root.join("Images")).unwrap();
    fs::write(root.join("Images/photo.jpg"), "original").unwrap();
    fs::write(root.join("Images/photo-1.jpg"), "copy").unwrap();
    let (tx, rx) = mpsc::channel();
    let watch_root = root.clone();
    let _watch = watcher::start(&root, move |batch| {
        for (name, st) in batch.unwrap() {
            if let Some(item) = classify(&watch_root, &defaults(), &name, st) {
                tx.send(process_batch(&watch_root, vec![item], true).pop().unwrap())
                    .unwrap();
            }
        }
    })
    .unwrap();
    fs::write(root.join("existing.txt"), "only updated").unwrap();
    fs::write(root.join("photo.jpg.crdownload"), "photo").unwrap();
    fs::rename(root.join("photo.jpg.crdownload"), root.join("photo.jpg")).unwrap();
    fs::write(root.join("new.txt"), "first").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    fs::write(root.join("new.txt"), "finished").unwrap();
    for _ in 0..2 {
        let r = rx
            .recv_timeout(Duration::from_secs(12))
            .expect("native watch event");
        assert!(r.error.is_none(), "{r:?}");
        if r.name == "photo.jpg" {
            assert!(r.automatic);
            assert_eq!(r.renamed.as_deref(), Some("photo-2.jpg"));
        }
    }
    assert!(root.join("existing.txt").exists());
    assert_eq!(
        fs::read(root.join("Documents").join("new.txt")).unwrap(),
        b"finished"
    );
    assert_eq!(
        fs::read(root.join("Images/photo.jpg")).unwrap(),
        b"original"
    );
    assert_eq!(fs::read(root.join("Images/photo-1.jpg")).unwrap(), b"copy");
    assert_eq!(fs::read(root.join("Images/photo-2.jpg")).unwrap(), b"photo");
}
