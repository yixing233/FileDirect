use crate::organize::{validate, Outcome, Rule};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, time::Duration};

const URL: &str = "https://raw.githubusercontent.com/yixing233/FileDirect-rules/main/rules.json";
const LIMIT: usize = 256 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub version: u32,
    pub rules: Vec<Rule>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::parse(include_bytes!("../rules.json")).expect("invalid bundled rules")
    }
}

impl Catalog {
    // Reconstruct the last pre-cloud catalog for upgrades from 0.2.x.
    pub fn legacy() -> Self {
        let mut previous = Self {
            version: 0,
            ..Self::default()
        };
        previous.rules.retain(|r| r.name != "安装包");
        if let Some(code) = previous.rules.iter_mut().find(|r| r.name == "代码") {
            code.extensions
                .retain(|ext| !matches!(ext.as_str(), "json" | "magpie-backup"));
        }
        previous
    }

    fn parse(bytes: &[u8]) -> Outcome<Self> {
        if bytes.len() > LIMIT {
            return Err("云端规则文件过大。".into());
        }
        let mut catalog: Self = serde_json::from_slice(bytes).map_err(|_| "云端规则格式有误。")?;
        if catalog.version == 0 || !(1..=64).contains(&catalog.rules.len()) {
            return Err("云端规则版本或类别数量无效。".into());
        }
        let count: usize = catalog.rules.iter().map(|r| r.extensions.len()).sum();
        validate(&mut catalog.rules)?;
        let mut names = HashSet::new();
        let mut extensions = HashSet::new();
        for r in &catalog.rules {
            if r.name.chars().any(char::is_control) || !names.insert(&r.name) {
                return Err("云端规则名称重复或无效。".into());
            }
            extensions.extend(&r.extensions);
        }
        if extensions.len() != count {
            return Err("云端规则包含重复后缀。".into());
        }
        Ok(catalog)
    }

    // Only genuinely new suffixes may be added to existing folders. A full
    // merge would undo local deletions on each update.
    pub fn additions(&self, previous: &Self) -> Outcome<Vec<Rule>> {
        if previous
            .rules
            .iter()
            .any(|r| !self.rules.iter().any(|new| new.name == r.name))
        {
            return Err("云端规则缺少已有类别，已保留当前版本。".into());
        }
        let prior: HashSet<_> = previous.rules.iter().flat_map(|r| &r.extensions).collect();
        let mut additions = self.rules.clone();
        for rule in &mut additions {
            rule.extensions.retain(|ext| !prior.contains(ext));
        }
        additions.retain(|r| !r.extensions.is_empty());
        Ok(additions)
    }

    pub fn merge(&self, rules: &mut Vec<Rule>, additions: &[Rule]) {
        let used: HashSet<_> = rules
            .iter()
            .flat_map(|r| r.extensions.iter().cloned())
            .collect();
        for mut rule in additions.iter().cloned() {
            rule.extensions.retain(|ext| !used.contains(ext));
            if rule.extensions.is_empty() {
                continue;
            }
            if let Some(local) = rules.iter_mut().find(|r| r.name == rule.name) {
                local.extensions.extend(rule.extensions);
            } else if !self.rules.iter().any(|prev| prev.name == rule.name) {
                rules.push(rule);
            }
        }
    }
}

pub async fn fetch() -> Outcome<Catalog> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "无法初始化 GitHub 连接。")?;
    let mut response = client
        .get(URL)
        .send()
        .await
        .map_err(|_| "无法连接 GitHub，请检查网络后重试。")?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!("GitHub 返回 {}。", response.status()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "下载云端规则中断。")? {
        if bytes.len() + chunk.len() > LIMIT {
            return Err("云端规则文件过大。".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Catalog::parse(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unsafe_incomplete_or_ambiguous_rules() {
        let mut data = serde_json::to_value(Catalog::default()).unwrap();
        for invalid in ["../escape", "C:\\temp", "CON", "a/b"] {
            data["rules"][0]["dest"] = invalid.into();
            assert!(Catalog::parse(&serde_json::to_vec(&data).unwrap()).is_err());
        }
        data["rules"][0]["dest"] = "Images".into();
        data["rules"][0]["extensions"][0] = ".PDF".into();
        assert!(Catalog::parse(&serde_json::to_vec(&data).unwrap()).is_err());
        assert!(Catalog::parse(b"{}").is_err());
        assert!(Catalog::parse(&vec![0; LIMIT + 1]).is_err());
    }
}
