use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    #[default]
    Fast,
    Thorough,
}
impl Profile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Thorough => "Thorough",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    OpenRouter,
    Anthropic,
    Mistral,
}
impl Provider {
    pub const ALL: [Self; 3] = [Self::OpenRouter, Self::Anthropic, Self::Mistral];

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter",
            Self::Anthropic => "Anthropic",
            Self::Mistral => "Mistral",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFamily {
    #[default]
    Claude,
    Mistral,
}
impl ModelFamily {
    pub const ALL: [Self; 2] = [Self::Claude, Self::Mistral];

    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Mistral => "Mistral 5",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub family: ModelFamily,
    pub profile: Profile,
}
impl Model {
    pub fn new(provider: Provider, openrouter_models: ModelFamily, profile: Profile) -> Self {
        let family = match provider {
            Provider::OpenRouter => openrouter_models,
            Provider::Anthropic => ModelFamily::Claude,
            Provider::Mistral => ModelFamily::Mistral,
        };
        Self { family, profile }
    }
    pub fn id(self, provider: Provider) -> &'static str {
        use {ModelFamily as F, Profile as P, Provider as R};
        match (provider, self.family, self.profile) {
            (R::OpenRouter, F::Claude, P::Fast) => "anthropic/claude-haiku-5.5",
            (R::OpenRouter, F::Claude, P::Thorough) => "anthropic/claude-sonnet-5.5",
            (R::OpenRouter, F::Mistral, P::Fast) => "mistralai/mistral-5-nano",
            (R::OpenRouter, F::Mistral, P::Thorough) => "mistralai/mistral-5-flash",
            (R::Anthropic, _, P::Fast) => "claude-haiku-5-5",
            (R::Anthropic, _, P::Thorough) => "claude-sonnet-5-5",
            (R::Mistral, _, P::Fast) => "mistral-5-nano",
            (R::Mistral, _, P::Thorough) => "mistral-5-flash",
        }
    }
    pub(super) fn name(self) -> &'static str {
        match (self.family, self.profile) {
            (ModelFamily::Claude, Profile::Fast) => "Haiku 5.5",
            (ModelFamily::Claude, Profile::Thorough) => "Sonnet 5.5",
            (ModelFamily::Mistral, Profile::Fast) => "Mistral 5 Nano",
            (ModelFamily::Mistral, Profile::Thorough) => "Mistral 5 Flash",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match (self.family, self.profile) {
            (ModelFamily::Claude, Profile::Fast) => "Fast",
            (ModelFamily::Claude, Profile::Thorough) => "Thorough",
            (ModelFamily::Mistral, Profile::Fast) => "Fast · Mistral 5",
            (ModelFamily::Mistral, Profile::Thorough) => "Thorough · Mistral 5",
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub provider: Provider,
    pub anthropic_api_key: String,
    #[serde(skip)]
    pub anthropic_environment_key: String,
    pub mistral_api_key: String,
    #[serde(skip)]
    pub mistral_environment_key: String,
    pub openrouter_models: ModelFamily,
    pub api_key: String,
    pub automatic: bool,
    pub profile: Profile,
    #[serde(skip)]
    pub environment_key: String,
}
impl Config {
    pub fn model(&self) -> Model {
        Model::new(self.provider, self.openrouter_models, self.profile)
    }
    pub fn key(&self) -> &str {
        self.key_for(self.provider)
    }
    pub fn key_for(&self, provider: Provider) -> &str {
        let (saved, environment) = match provider {
            Provider::OpenRouter => (&self.api_key, &self.environment_key),
            Provider::Anthropic => (&self.anthropic_api_key, &self.anthropic_environment_key),
            Provider::Mistral => (&self.mistral_api_key, &self.mistral_environment_key),
        };
        if saved.is_empty() {
            environment
        } else {
            saved
        }
    }
    /// Keep an unchanged environment key in memory. Editing or clearing the field
    /// disables its environment fallback for this session.
    pub fn apply_key_edit(&mut self, provider: Provider, input: &str) {
        let key = input.trim();
        if key == self.key_for(provider) {
            return;
        }
        let (saved, fallback) = match provider {
            Provider::OpenRouter => (&mut self.api_key, &mut self.environment_key),
            Provider::Anthropic => (
                &mut self.anthropic_api_key,
                &mut self.anthropic_environment_key,
            ),
            Provider::Mistral => (&mut self.mistral_api_key, &mut self.mistral_environment_key),
        };
        *saved = key.to_owned();
        fallback.clear();
    }
    pub fn path() -> Result<PathBuf> {
        let root = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .context("Set HOME or XDG_CONFIG_HOME to save summary settings")?;
        Ok(root.join("hn/summary.json"))
    }
    pub fn load(path: &Path) -> Result<Self> {
        let mut fresh = false;
        let mut config = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .context("Cannot read summary settings; fix summary.json")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fresh = true;
                Self::default()
            }
            Err(e) => return Err(e).context("Cannot read summary settings"),
        };
        config.environment_key = std::env::var("OPENROUTER_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_owned();
        config.anthropic_environment_key = std::env::var("ANTHROPIC_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_owned();
        config.mistral_environment_key = std::env::var("MISTRAL_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_owned();
        if fresh {
            if let Some(provider) = Provider::ALL
                .into_iter()
                .find(|&p| !config.key_for(p).is_empty())
            {
                config.provider = provider;
            }
        }
        Ok(config)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let parent = path.parent().context("Settings need a directory")?;
        fs::create_dir_all(parent)?;
        let temp = parent.join(format!(".summary-{}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temp)?;
            file.write_all(&serde_json::to_vec_pretty(self)?)?;
            file.sync_all()?;
            fs::rename(&temp, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result.context("Could not save summary settings")
    }
}
