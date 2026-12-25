use super::*;

#[cfg(windows)]
mod windows {
    use super::*;
    use std::io::{Read, Write};
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    const ORIGIN: &str = "chrome-extension://mgjabmjiedoedabpfhcmclddopkbiogi/";
    const HOST: &str = "app.filedirect.downloads";
    const EXTENSION: &[(&str, &[u8])] = &[
        (
            "manifest.json",
            include_bytes!("../../../browser/manifest.json"),
        ),
        ("worker.js", include_bytes!("../../../browser/worker.js")),
        ("icon.png", include_bytes!("../../icons/icon.png")),
    ];

    fn keys() -> impl Iterator<Item = String> {
        [r"Microsoft\Edge", r"Google\Chrome"]
            .into_iter()
            .map(|vendor| format!(r"Software\{vendor}\NativeMessagingHosts\{HOST}"))
    }

    fn write_changed(file: &Path, bytes: &[u8]) -> Outcome<()> {
        if fs::read(file).ok().as_deref() == Some(bytes) {
            return Ok(());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(file.parent().unwrap()).map_err(message)?;
        tmp.write_all(bytes).map_err(message)?;
        tmp.persist(file).map_err(message)?;
        Ok(())
    }

    pub(crate) fn register(file: &Path) -> Outcome<()> {
        let ext = file.with_file_name("BrowserExtension");
        fs::create_dir_all(&ext).map_err(message)?;
        for (name, bytes) in EXTENSION {
            write_changed(&ext.join(name), bytes)?;
        }
        let manifest = file.with_file_name("browser-host.json");
        let host = serde_json::json!({
            "name": HOST,
            "description": "FileDirect Downloads",
            "path": std::env::current_exe().map_err(message)?,
            "type": "stdio",
            "allowed_origins": [ORIGIN],
        });
        write_changed(&manifest, host.to_string().as_bytes())?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for path in keys() {
            let (key, _) = hkcu.create_subkey(path).map_err(message)?;
            key.set_value("", &manifest.as_os_str()).map_err(message)?;
        }
        Ok(())
    }

    pub(crate) fn unregister(file: &Path) -> Outcome<()> {
        let manifest = file.with_file_name("browser-host.json");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for path in keys() {
            let current = hkcu
                .open_subkey(&path)
                .and_then(|k| k.get_value::<String, _>(""));
            match current {
                Ok(value) if Path::new(&value) == manifest => {
                    hkcu.delete_subkey(path).map_err(message)?
                }
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(message(e)),
                _ => (),
            }
        }
        Ok(())
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        name: String,
    }

    fn answer(file: &Path, mut reader: impl Read) -> Outcome<serde_json::Value> {
        let mut prefix = [0; 4];
        reader.read_exact(&mut prefix).map_err(message)?;
        let len = u32::from_le_bytes(prefix);
        if !(1..=4096).contains(&len) {
            return Err("无效的请求长度".into());
        }
        let mut bytes = vec![0; len as usize];
        reader.read_exact(&mut bytes).map_err(message)?;
        let request: Request = serde_json::from_slice(&bytes).map_err(message)?;
        // Only read the last atomic snapshot. Never start watchers or update settings here.
        let data: Library =
            serde_json::from_slice(&fs::read(file).map_err(message)?).map_err(message)?;
        let Some(folder) = data
            .folders
            .iter()
            .find(|f| Some(&f.path) == data.browser.as_ref() && f.enabled)
        else {
            return Ok(serde_json::json!({"enabled": false}));
        };
        let filename = download_path(&folder.path, &folder.rules, &request.name)?;
        Ok(serde_json::json!({ "enabled": true, "filename": filename }))
    }

    pub fn serve(identifier: &str) -> bool {
        if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(ORIGIN)) {
            return false;
        }
        let response = dirs::config_dir()
            .and_then(|dir| {
                answer(
                    &dir.join(identifier).join("folders.json"),
                    io::stdin().lock(),
                )
                .ok()
            })
            .unwrap_or_else(|| serde_json::json!({"error": true}))
            .to_string();
        let mut out = io::stdout().lock();
        let _ = out
            .write_all(&(response.len() as u32).to_le_bytes())
            .and_then(|_| out.write_all(response.as_bytes()))
            .and_then(|_| out.flush());
        true
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn request(name: &str) -> Vec<u8> {
            let input = serde_json::json!({"name": name}).to_string();
            [
                (input.len() as u32).to_le_bytes().as_slice(),
                input.as_bytes(),
            ]
            .concat()
        }

        #[test]
        fn uses_live_rules_and_preserves_existing_downloads() {
            let temp = tempfile::tempdir().unwrap();
            let file = temp.path().join("folders.json");
            let mut data = Library::default();
            data.add(temp.path()).unwrap();
            let root = data.folders[0].path.clone();
            data.browser = Some(root.clone());
            let query = |name| answer(&file, request(name).as_slice()).unwrap();
            data.save(&file).unwrap();
            assert_eq!(query("资料.tar.gz")["enabled"], false);
            data.folders[0].enabled = true;
            data.folders[0].rules = vec![Rule {
                name: "测试".into(),
                enabled: true,
                dest: "资料包".into(),
                extensions: vec!["gz".into(), "tmp".into()],
            }];
            data.save(&file).unwrap();
            assert_eq!(query("资料.tar.GZ")["filename"], "资料包/资料.tar.GZ");
            let dir = root.join("资料包");
            assert!(!dir.exists());
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("资料.tar.GZ"), "old").unwrap();
            assert_eq!(query("资料.tar.GZ")["filename"], "资料包/资料-1.tar.GZ");
            for name in ["../a.gz", "a.tmp", "a.zip", "a:foo.gz", "CON.gz", ".a.gz"] {
                assert!(query(name)["filename"].is_null());
            }
            data.folders[0].rules[0].enabled = false;
            data.save(&file).unwrap();
            assert!(query("资料.tar.GZ")["filename"].is_null());
            assert!(answer(&file, &u32::MAX.to_le_bytes()[..]).is_err());
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::{register, serve, unregister};

#[cfg(not(windows))]
pub(crate) fn unregister(_: &Path) -> Outcome<()> {
    Ok(())
}

#[tauri::command]
pub async fn browser_info(app: AppHandle) -> Outcome<PathBuf> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(message)?
        .join("BrowserExtension"))
}

#[tauri::command]
pub async fn configure_browser(app: AppHandle, path: Option<PathBuf>) -> Outcome<()> {
    access(app, move |s, _| {
        let mut data = s.data.clone();
        if let Some(root) = &path {
            let index = data.find(root)?;
            if !data.folders[index].enabled {
                return Err("请先开启下载目录的自动整理。".into());
            }
            check_root(root)?;
            #[cfg(windows)]
            windows::register(&s.file)?;
            #[cfg(not(windows))]
            return Err("浏览器下载暂时只支持 Windows。".into());
        } else {
            unregister(&s.file)?;
        }
        data.browser = path;
        s.commit(data)
    })
    .await
}
