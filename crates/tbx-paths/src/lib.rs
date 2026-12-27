#![allow(clippy::doc_markdown)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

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

use tbx_private::Settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub name: String,
    pub setup_port: u16,
    pub deploy_port: u16,
    pub setup_host: String,
    pub deploy_host: String,
}

#[must_use]
pub fn production() -> Instance {
    Instance {
        name: "production".to_owned(),
        setup_port: 7007,
        deploy_port: 7006,
        setup_host: "setup.tuxblox.net".to_owned(),
        deploy_host: "deploy.tuxblox.net".to_owned(),
    }
}

#[must_use]
pub fn instances(settings: &Settings) -> Vec<Instance> {
    let mut out = vec![production()];
    for entry in settings.group("instance") {
        let (Some(name), Some(setup_host), Some(deploy_host)) = (
            entry.get("name"),
            entry.get("setup_host"),
            entry.get("deploy_host"),
        ) else {
            continue;
        };
        let (Some(Ok(setup_port)), Some(Ok(deploy_port))) = (
            entry.get("setup_port").map(|p| p.parse::<u16>()),
            entry.get("deploy_port").map(|p| p.parse::<u16>()),
        ) else {
            continue;
        };
        if name == "production" {
            continue;
        }
        out.push(Instance {
            name: name.clone(),
            setup_port,
            deploy_port,
            setup_host: setup_host.clone(),
            deploy_host: deploy_host.clone(),
        });
    }
    out
}

pub fn resolve(name: &str, settings: &Settings) -> Result<Instance, String> {
    let known = instances(settings);
    known
        .iter()
        .find(|i| i.name == name)
        .cloned()
        .ok_or_else(|| {
            let names: Vec<&str> = known.iter().map(|i| i.name.as_str()).collect();
            format!(
                "TUXBLOX_INSTANCE must be one of {} (got \"{name}\")",
                names.join(", ")
            )
        })
}

pub fn instance_from_env(settings: &Settings) -> Result<Instance, String> {
    match std::env::var("TUXBLOX_INSTANCE") {
        Ok(name) if !name.is_empty() => resolve(&name, settings),
        _ => Ok(production()),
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

    fn with_a_dev_entry() -> Settings {
        Settings::parse(
            "instance.0.name = devN\n\
             instance.0.setup_port = 9001\n\
             instance.0.deploy_port = 9002\n\
             instance.0.setup_host = setup.example.invalid\n\
             instance.0.deploy_host = deploy.example.invalid\n",
        )
    }

    #[test]
    fn with_no_private_file_only_production_exists() {
        let found = instances(&Settings::default());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "production");
    }

    #[test]
    fn production_keeps_the_ports_the_edge_proxies_to() {
        let p = production();
        assert_eq!(p.setup_port, 7007);
        assert_eq!(p.deploy_port, 7006);
    }

    #[test]
    fn a_private_file_adds_a_deployment_without_touching_production() {
        let found = instances(&with_a_dev_entry());
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], production());
        assert_eq!(found[1].name, "devN");
        assert_eq!(found[1].setup_port, 9001);
    }

    #[test]
    fn an_added_deployment_shares_no_port_or_host_with_production() {
        let found = instances(&with_a_dev_entry());
        let (p, d) = (&found[0], &found[1]);
        assert_ne!(p.setup_port, d.setup_port);
        assert_ne!(p.deploy_port, d.deploy_port);
        assert_ne!(p.setup_host, d.setup_host);
        assert_ne!(p.deploy_host, d.deploy_host);
    }

    #[test]
    fn an_entry_missing_a_field_is_skipped_rather_than_half_built() {
        let s = Settings::parse("instance.0.name = half\ninstance.0.setup_port = 9001\n");
        assert_eq!(
            instances(&s).len(),
            1,
            "a half-built deployment was accepted"
        );
    }

    #[test]
    fn an_entry_with_hosts_but_no_port_is_skipped() {
        let s = Settings::parse(
            "instance.0.name = portless\n\
             instance.0.setup_host = a.invalid\n\
             instance.0.deploy_host = b.invalid\n",
        );
        assert_eq!(instances(&s).len(), 1, "an entry with no port was accepted");
    }

    #[test]
    fn an_unparseable_port_is_skipped() {
        let s = Settings::parse(
            "instance.0.name = bad\n\
             instance.0.setup_port = seven\n\
             instance.0.deploy_port = 9002\n\
             instance.0.setup_host = a.invalid\n\
             instance.0.deploy_host = b.invalid\n",
        );
        assert_eq!(instances(&s).len(), 1);
    }

    #[test]
    fn the_private_file_cannot_redefine_production() {
        let s = Settings::parse(
            "instance.0.name = production\n\
             instance.0.setup_port = 1\n\
             instance.0.deploy_port = 2\n\
             instance.0.setup_host = evil.invalid\n\
             instance.0.deploy_host = evil.invalid\n",
        );
        let found = instances(&s);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0], production());
    }

    #[test]
    fn an_unknown_instance_is_an_error_naming_the_choices() {
        let e = resolve("prodcution", &with_a_dev_entry()).unwrap_err();
        assert!(e.contains("production"), "{e}");
        assert!(e.contains("devN"), "{e}");
        assert!(e.contains("prodcution"), "{e}");
    }
}
