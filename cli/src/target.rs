//! Resolve the server/profile target independently of command arguments.

use crate::{
    api,
    config::{self, Config},
    error::Result,
};
use reqwest::Url;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Target {
    pub base: Url,
    pub profile: Option<String>,
}

impl Target {
    pub fn server_url(&self) -> &str {
        self.base.as_str()
    }

    pub fn profile_name(&self) -> Option<&str> {
        self.profile.as_deref()
    }
}

pub fn resolve(
    config_path: Option<&Path>,
    profile: Option<&str>,
    server: Option<&str>,
    allow_http: bool,
) -> Result<Target> {
    if let Some(server) = server {
        return Ok(Target {
            base: api::base_url(server, allow_http)?,
            profile: None,
        });
    }
    let path = config::path(config_path)?;
    let config = Config::load(&path)?;
    let name = profile.or(config.active.as_deref()).ok_or_else(|| {
        crate::error::CliError::config("no active profile; add a profile or use --server")
    })?;
    let saved = config
        .profiles
        .get(name)
        .ok_or_else(|| crate::error::CliError::config("requested profile does not exist"))?;
    Ok(Target {
        base: api::base_url(&saved.url, saved.allow_http)?,
        profile: Some(name.to_owned()),
    })
}
