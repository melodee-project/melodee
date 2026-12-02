use crate::{
    api::base_url,
    error::{CliError, Result},
    io::read_file,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const LIMIT: u64 = 256 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub url: String,
    #[serde(default)]
    pub allow_http: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 1,
            active: None,
            profiles: BTreeMap::new(),
        }
    }
}

pub fn path(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.to_owned());
    }
    if let Some(p) = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(p.join("melodee/config.toml"));
    }
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| CliError::config("set HOME, XDG_CONFIG_HOME, or --config"))?;
    Ok(home.join(".config/melodee/config.toml"))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        match fs::symlink_metadata(path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Ok(m) if m.is_file() => {}
            _ => {
                return Err(CliError::config(
                    "configuration must be a readable regular file, not a symlink",
                ));
            }
        }
        let data = read_file(path, LIMIT)
            .map_err(|_| CliError::config("configuration unreadable or too large"))?;
        let data = std::str::from_utf8(&data)
            .map_err(|_| CliError::config("configuration is not UTF-8"))?;
        let config: Self = toml::from_str(data)
            .map_err(|_| CliError::config("invalid configuration TOML or unknown field"))?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != 1 || self.profiles.len() > 100 {
            return Err(CliError::config(
                "unsupported configuration version or profile count",
            ));
        }
        if self
            .active
            .as_ref()
            .is_some_and(|name| !self.profiles.contains_key(name))
        {
            return Err(CliError::config("active profile does not exist"));
        }
        for (name, p) in &self.profiles {
            if !valid_name(name) {
                return Err(CliError::config("invalid profile name"));
            }
            base_url(&p.url, p.allow_http)?;
        }
        Ok(())
    }

    pub fn resolve(&self, name: Option<&str>) -> Result<&Profile> {
        let name = name
            .or(self.active.as_deref())
            .ok_or_else(|| CliError::config("no active profile; add a profile or use --server"))?;
        self.profiles
            .get(name)
            .ok_or_else(|| CliError::config("requested profile does not exist"))
    }

    pub fn add(&mut self, name: String, url: String, allow_http: bool) -> Result<()> {
        if !valid_name(&name) || self.profiles.contains_key(&name) || self.profiles.len() >= 100 {
            return Err(CliError::config(
                "invalid, duplicate or too many profiles (max 100)",
            ));
        }
        let url = base_url(&url, allow_http)?.to_string();
        self.profiles
            .insert(name.clone(), Profile { url, allow_http });
        if self.active.is_none() {
            self.active = Some(name);
        }
        Ok(())
    }

    pub fn select(&mut self, name: String) -> Result<()> {
        if !self.profiles.contains_key(&name) {
            return Err(CliError::config("profile does not exist"));
        }
        self.active = Some(name);
        Ok(())
    }
}

struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Serialize cooperative writers and replace only a fully written configuration.
pub fn update(path: &Path, f: impl FnOnce(&mut Config) -> Result<()>) -> Result<Config> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|_| CliError::config("cannot create configuration directory"))?;
    let mut lock_name = path.as_os_str().to_owned();
    lock_name.push(".lock");
    let lock_name = PathBuf::from(lock_name);
    let _file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_name)
        .map_err(|_| {
            CliError::config(
                "configuration is locked or not writable; inspect stale lock before removing it",
            )
        })?;
    let _lock = Lock(lock_name);
    let mut config = Config::load(path)?;
    f(&mut config)?;
    config.validate()?;
    let data = toml::to_string_pretty(&config)
        .map_err(|_| CliError::config("cannot serialize configuration"))?;
    if data.len() as u64 > LIMIT {
        return Err(CliError::config("configuration exceeds size limit"));
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| CliError::config("cannot stage configuration"))?;
    temp.write_all(data.as_bytes())
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|_| CliError::config("cannot write staged configuration"))?;
    temp.persist(path)
        .map_err(|_| CliError::config("cannot replace configuration"))?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_is_non_destructive_on_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        update(&path, |c| {
            c.add("dev".into(), "http://localhost:3000".into(), false)
        })
        .unwrap();
        let before = fs::read(&path).unwrap();
        assert!(
            update(&path, |c| c.add(
                "dev".into(),
                "https://other.test".into(),
                false
            ))
            .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(Config::load(&path).unwrap().active.as_deref(), Some("dev"));
    }
    #[test]
    fn unsupported_schema_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "schema_version = 99\n").unwrap();
        assert!(Config::load(&path).is_err());
    }
}
