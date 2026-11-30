use std::collections::BTreeMap;

const MAX_BYTES: usize = 256 * 1024;
const MAX_LINES: usize = 4096;

#[derive(Default)]
pub(super) struct Ini {
    values: BTreeMap<(String, String), String>,
    key_order: BTreeMap<String, Vec<String>>,
}

impl Ini {
    pub(super) fn parse(source: &str) -> Result<Self, String> {
        if source.len() > MAX_BYTES {
            return Err("设置文件超过 256 KiB".into());
        }
        let mut ini = Self::default();
        let mut section = String::new();
        for (index, raw) in source.lines().enumerate() {
            if index >= MAX_LINES {
                return Err("设置文件超过 4096 行".into());
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                let Some(name) = line.strip_prefix('[').and_then(|v| v.strip_suffix(']')) else {
                    return Err(format!("第 {} 行区段格式错误", index + 1));
                };
                if name.trim().is_empty() || name.contains(['\r', '\n', '\0']) {
                    return Err(format!("第 {} 行区段名称无效", index + 1));
                }
                section = name.trim().to_string();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("第 {} 行缺少 =", index + 1));
            };
            let key = key.trim();
            if section.is_empty() || key.is_empty() || key.contains(['\r', '\n', '\0']) {
                return Err(format!("第 {} 行键名无效", index + 1));
            }
            let identity = (section.clone(), key.to_string());
            if !ini.values.contains_key(&identity) {
                ini.key_order
                    .entry(section.clone())
                    .or_default()
                    .push(key.to_string());
            }
            ini.values.insert(identity, value.trim().to_string());
        }
        Ok(ini)
    }

    pub(super) fn string(&self, section: &str, key: &str, default: &str) -> String {
        self.values
            .get(&(section.to_string(), key.to_string()))
            .cloned()
            .unwrap_or_else(|| default.to_string())
    }

    pub(super) fn integer(&self, section: &str, key: &str, default: i64) -> Result<i64, String> {
        let Some(value) = self.values.get(&(section.to_string(), key.to_string())) else {
            return Ok(default);
        };
        value
            .parse::<i64>()
            .map_err(|_| format!("[{section}] {key} 不是整数"))
    }

    pub(super) fn boolean(&self, section: &str, key: &str, default: bool) -> Result<bool, String> {
        Ok(self.integer(section, key, i64::from(default))? != 0)
    }

    pub(super) fn lines(
        &self,
        section: &str,
        count_key: &str,
        prefix: &str,
    ) -> Result<Vec<String>, String> {
        let count = self.integer(section, count_key, 0)?;
        let count =
            usize::try_from(count).map_err(|_| format!("[{section}] {count_key} 不能为负数"))?;
        if count > 1024 {
            return Err(format!("[{section}] {count_key} 超过 1024"));
        }
        Ok((0..count)
            .map(|index| self.string(section, &format!("{prefix}{index}"), ""))
            .collect())
    }

    pub(super) fn entries(&self, section: &str) -> Vec<(String, String)> {
        self.key_order
            .get(section)
            .into_iter()
            .flatten()
            .filter_map(|key| {
                self.values
                    .get(&(section.to_string(), key.clone()))
                    .map(|value| (key.clone(), value.clone()))
            })
            .collect()
    }
}
