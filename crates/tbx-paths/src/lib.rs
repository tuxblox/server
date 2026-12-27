#![allow(clippy::doc_markdown)]

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    #[must_use]
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Paths { root: root.into() }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn var(&self) -> PathBuf {
        self.root.join("var")
    }

    #[must_use]
    pub fn data(&self) -> PathBuf {
        self.var().join("data")
    }

    #[must_use]
    pub fn private(&self) -> PathBuf {
        self.var().join("private")
    }

    #[must_use]
    pub fn static_root(&self) -> PathBuf {
        self.root.join("static")
    }

    #[must_use]
    pub fn releases(&self) -> PathBuf {
        self.var().join("releases")
    }

    #[must_use]
    pub fn logs(&self) -> PathBuf {
        self.var().join("logs")
    }

    #[must_use]
    pub fn tmp(&self) -> PathBuf {
        self.var().join("tmp")
    }

    #[must_use]
    pub fn roblox_history(&self) -> PathBuf {
        self.data().join("roblox-history.json")
    }

    #[must_use]
    pub fn flag_sets(&self) -> PathBuf {
        self.data().join("flag-sets")
    }

    #[must_use]
    pub fn config_keys(&self) -> PathBuf {
        self.private().join("config-keys.json")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instance {
    pub name: &'static str,
    pub setup_port: u16,
    pub deploy_port: u16,
    pub setup_host: &'static str,
    pub deploy_host: &'static str,
}

const PRODUCTION: Instance = Instance {
    name: "production",
    setup_port: 7007,
    deploy_port: 7006,
    setup_host: "setup.tuxblox.net",
    deploy_host: "deploy.tuxblox.net",
};

const DEV1: Instance = Instance {
    name: "dev1",
    setup_port: 7017,
    deploy_port: 7016,
    setup_host: "setup.devcdn1.tuxblox.net",
    deploy_host: "deploy.devcdn1.tuxblox.net",
};

pub const INSTANCES: [Instance; 2] = [PRODUCTION, DEV1];

pub fn instance(name: &str) -> Result<Instance, String> {
    INSTANCES
        .iter()
        .find(|i| i.name == name)
        .copied()
        .ok_or_else(|| {
            let known: Vec<&str> = INSTANCES.iter().map(|i| i.name).collect();
            format!(
                "TUXBLOX_INSTANCE must be one of {} (got \"{name}\")",
                known.join(", ")
            )
        })
}

pub fn instance_from_env() -> Result<Instance, String> {
    match std::env::var("TUXBLOX_INSTANCE") {
        Ok(name) if !name.is_empty() => instance(&name),
        _ => Ok(PRODUCTION),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Paths {
        Paths::from_root("/var/www/tuxblox")
    }

    #[test]
    fn every_path_derives_from_the_one_root() {
        let p = Paths::from_root("/anywhere/else");
        assert!(p.releases().starts_with("/anywhere/else"));
        assert!(p.config_keys().starts_with("/anywhere/else"));
        assert!(p.static_root().starts_with("/anywhere/else"));
    }

    #[test]
    fn mutable_state_sits_under_var_and_served_content_does_not() {
        let p = paths();
        for under_var in [p.releases(), p.logs(), p.tmp(), p.data(), p.private()] {
            assert!(
                under_var.starts_with(p.var()),
                "{} escaped var",
                under_var.display()
            );
        }
        assert!(!p.static_root().starts_with(p.var()));
    }

    #[test]
    fn the_named_files_land_where_the_old_layout_put_them() {
        let p = paths();
        assert_eq!(p.var(), Path::new("/var/www/tuxblox/var"));
        assert_eq!(p.data(), Path::new("/var/www/tuxblox/var/data"));
        assert_eq!(p.private(), Path::new("/var/www/tuxblox/var/private"));
        assert_eq!(p.static_root(), Path::new("/var/www/tuxblox/static"));
        assert_eq!(p.releases(), Path::new("/var/www/tuxblox/var/releases"));
        assert_eq!(p.logs(), Path::new("/var/www/tuxblox/var/logs"));
        assert_eq!(p.tmp(), Path::new("/var/www/tuxblox/var/tmp"));
        assert_eq!(
            p.roblox_history(),
            Path::new("/var/www/tuxblox/var/data/roblox-history.json")
        );
        assert_eq!(
            p.flag_sets(),
            Path::new("/var/www/tuxblox/var/data/flag-sets")
        );
        assert_eq!(
            p.config_keys(),
            Path::new("/var/www/tuxblox/var/private/config-keys.json")
        );
    }

    #[test]
    fn the_config_keys_are_not_the_deploy_keys() {
        assert_ne!(
            paths().config_keys().file_name().unwrap(),
            "deploy-keys.json"
        );
    }

    #[test]
    fn production_and_dev1_share_no_port_or_host() {
        let p = instance("production").unwrap();
        let d = instance("dev1").unwrap();
        assert_ne!(p.setup_port, d.setup_port);
        assert_ne!(p.deploy_port, d.deploy_port);
        assert_ne!(p.setup_host, d.setup_host);
        assert_ne!(p.deploy_host, d.deploy_host);
    }

    #[test]
    fn the_development_ports_sit_outside_the_production_range() {
        let d = instance("dev1").unwrap();
        for port in [d.setup_port, d.deploy_port] {
            assert!(
                !(6999..=7010).contains(&port),
                "{port} is inside the cleared range"
            );
        }
    }

    #[test]
    fn production_keeps_the_ports_the_edge_proxies_to() {
        let p = instance("production").unwrap();
        assert_eq!(p.setup_port, 7007);
        assert_eq!(p.deploy_port, 7006);
    }

    #[test]
    fn an_unknown_instance_is_an_error_naming_the_choices() {
        let e = instance("prodcution").unwrap_err();
        assert!(e.contains("production"), "{e}");
        assert!(e.contains("dev1"), "{e}");
        assert!(e.contains("prodcution"), "{e}");
    }
}
