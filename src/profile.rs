//! DWebProfileStore V1 keys are identifiers, never relative filesystem paths.
use base64::{Engine, engine::general_purpose::URL_SAFE};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const BROWSER: &str = "web.browser.dweb";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProfileName {
    module: String,
    profile: String,
    private_session: Option<String>,
}

impl Default for ProfileName {
    fn default() -> Self {
        Self::browser("default").expect("valid default profile")
    }
}

impl ProfileName {
    pub fn browser(profile: &str) -> Option<Self> {
        Self::new(BROWSER, profile)
    }

    pub fn new(module: &str, profile: &str) -> Option<Self> {
        if profile.is_empty()
            || module
                .split('.')
                .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        {
            return None;
        }
        Some(Self {
            module: module.into(),
            profile: profile.into(),
            private_session: None,
        })
    }

    pub fn private(&self, id: &str) -> Option<Self> {
        if id.is_empty() {
            return None;
        }
        let mut profile = self.clone();
        profile.private_session = Some(id.into());
        Some(profile)
    }

    pub fn is_private(&self) -> bool {
        self.private_session.is_some()
    }

    pub fn key(&self) -> String {
        let mut key = format!("{}/{}", self.module, URL_SAFE.encode(&self.profile));
        if let Some(id) = &self.private_session {
            key.push_str(&format!("@{}.incognito", URL_SAFE.encode(id)));
        }
        key
    }

    pub fn parse(key: &str) -> Option<Self> {
        fn decode(value: &str) -> Option<String> {
            String::from_utf8(URL_SAFE.decode(value).ok()?).ok()
        }
        let (module, tail) = key.split_once('/')?;
        let (name, session) = tail
            .split_once('@')
            .map_or((tail, None), |(name, id)| (name, Some(id)));
        let profile = Self::new(module, &decode(name)?)?;
        match session {
            None => Some(profile),
            Some(id) => profile.private(&decode(id.strip_suffix(".incognito")?)?),
        }
    }

    pub fn cache_dir(&self, root: &Path) -> Option<PathBuf> {
        if self.is_private() {
            None
        } else if self == &Self::default() {
            Some(root.join("Default"))
        } else {
            Some(root.join(format!(
                "Profile-{:x}",
                Sha256::digest(self.key().as_bytes())
            )))
        }
    }

    pub fn library_dir(&self, root: &Path) -> Option<PathBuf> {
        if self == &Self::default() {
            Some(root.to_owned())
        } else {
            self.cache_dir(root)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_keys_round_trip_with_padding_and_unicode() {
        let normal = ProfileName::default();
        assert_eq!(normal.key(), "web.browser.dweb/ZGVmYXVsdA==");
        let private = normal.private("A").unwrap();
        assert_eq!(
            private.key(),
            "web.browser.dweb/ZGVmYXVsdA==@QQ==.incognito"
        );
        for p in [
            normal,
            private,
            ProfileName::new("demo.app.dweb", "档案/@+")
                .unwrap()
                .private("🦀")
                .unwrap(),
        ] {
            assert_eq!(ProfileName::parse(&p.key()), Some(p));
        }
        for bad in [
            "*",
            "../QQ==",
            "mod/@@",
            "mod/QQ==@.incognito",
            "mod/QQ==@YQ==",
            "mod/_w==",
            "mod//QQ==",
        ] {
            assert!(ProfileName::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn stable_separate_directories_for_modules_and_profiles() {
        let root = Path::new("/example/root");
        let default = ProfileName::default();
        assert_eq!(default.cache_dir(root), Some(root.join("Default")));
        assert_eq!(default.library_dir(root).as_deref(), Some(root));
        let profile = ProfileName::browser("../../A").unwrap();
        let path = profile.cache_dir(root).unwrap();
        assert_eq!(path.parent(), Some(root));
        assert_ne!(
            Some(path.clone()),
            ProfileName::new("other.dweb", "../../A")
                .unwrap()
                .cache_dir(root)
        );
        assert_ne!(
            Some(path),
            ProfileName::browser("../../a").unwrap().cache_dir(root)
        );
        assert_eq!(profile.private("A").unwrap().cache_dir(root), None);
        assert_eq!(profile.private("A").unwrap().library_dir(root), None);
    }
}
