//! Explicit project policies. A repository cannot silently enable writers, hide
//! diagnostics or make review findings blocking through a configuration file.
use crate::{report::Finding, rule::Rule};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub review: bool,
    pub application: bool,
    pub max_module_functions: Option<usize>,
    pub max_coupling: Option<usize>,
    pub max_public_functions: Option<usize>,
    pub max_added_dependencies: Option<usize>,
    pub deny_imports: Vec<Boundary>,
    pub forbid_calls: Vec<String>,
    pub allowed_paths: Vec<String>,
    pub exception: Vec<crate::audit::Exception>,
}

pub fn invalid(what: impl std::fmt::Display) -> Finding {
    Finding::error(
        "CONFIG001",
        format!("Invalid lint configuration: {what}"),
        "Check the TOML keys and project-relative names in --config.",
    )
}

impl Config {
    pub fn parse(source: &str) -> Result<Self, String> {
        let c: Self = toml::from_str(source).map_err(|e| e.to_string())?;
        crate::audit::validate(&c.exception)?;
        if c.max_public_functions.is_some() && !c.application {
            return Err("max_public_functions requires application = true".into());
        }
        for s in &c.allowed_paths {
            if !relative(s) {
                return Err(format!(
                    "invalid project-relative path {s:?}. Use an exact file or directory ending in /"
                ));
            }
        }
        for s in c
            .forbid_calls
            .iter()
            .chain(c.deny_imports.iter().flat_map(|r| [&r.from, &r.to]))
        {
            if !s.split('.').all(|part| {
                !part.is_empty() && part.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
            }) {
                return Err(format!("invalid qualified name {s:?}"));
            }
        }
        if c.forbid_calls.iter().any(|v| !v.contains('.')) {
            return Err("forbid_calls requires qualified function names".into());
        }
        Ok(c)
    }

    pub fn missing(&self, rule: Rule) -> Option<&'static str> {
        let field = rule.config_key()?;
        let present = match rule {
            Rule::EL514 => !self.allowed_paths.is_empty(),
            Rule::EL651 => !self.deny_imports.is_empty(),
            Rule::EL652 => self.max_module_functions.is_some(),
            Rule::EL653 => self.max_coupling.is_some(),
            Rule::EL654 => self.max_public_functions.is_some(),
            Rule::EL658 => !self.forbid_calls.is_empty(),
            _ => false,
        };
        (!present).then_some(field)
    }
    pub fn permits(&self, path: &str) -> bool {
        self.allowed_paths
            .iter()
            .any(|entry| path == entry || (entry.ends_with('/') && path.starts_with(entry)))
    }
}

pub(crate) fn relative(p: &str) -> bool {
    !p.contains(['\\', '*', '?', ':'])
        && !p.chars().any(char::is_control)
        && p.strip_suffix('/')
            .unwrap_or(p)
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

pub fn load(path: &Option<PathBuf>) -> Result<Config, String> {
    match path {
        None => Ok(Config::default()),
        Some(p) => {
            Config::parse(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
    }
}
