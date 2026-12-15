use std::path::PathBuf;

pub const MAC_CEF_API_HASH: &[u8] = b"e01e9208f887490aa249d57f56761ab9c0c3f7ac";
pub const SMOKE_TITLE: &str = "fde2e-renderer-ready";

pub struct LaunchOptions {
    pub url: String,
    pub data_dir: PathBuf,
    pub smoke: bool,
}

impl LaunchOptions {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut url = String::from(
            "data:text/html;charset=utf-8,%3Ctitle%3EFde2e%20Browser%3C/title%3E%3Ch1%3EFde2e%20Browser%3C/h1%3E",
        );
        let mut data_dir = None;
        let mut smoke = false;
        for arg in args {
            if let Some(value) = arg.strip_prefix("--url=") {
                if !value.starts_with("http://") && !value.starts_with("https://") {
                    return Err("The initial URL must use HTTP or HTTPS.".into());
                }
                url = value.into();
            } else if let Some(value) = arg.strip_prefix("--data-dir=") {
                let path = PathBuf::from(value);
                if !path.is_absolute() {
                    return Err("The data directory must be an absolute path.".into());
                }
                data_dir = Some(path);
            } else if arg == "--smoke-test" {
                smoke = true;
            } else {
                return Err(format!("Unknown argument {arg}"));
            }
        }
        let local_fixture = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(port, _)| port.parse::<std::num::NonZeroU16>().ok())
            .is_some();
        if smoke && (!local_fixture || data_dir.is_none()) {
            return Err(
                "The smoke test needs a loopback URL and a separate data directory.".into(),
            );
        }
        let data_dir = match data_dir {
            Some(path) => path,
            None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set.")?)
                .join("Library/Application Support/Fde2e Browser"),
        };
        Ok(Self {
            url,
            data_dir,
            smoke,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_direct_cef_switches() {
        assert!(LaunchOptions::parse(["--no-sandbox".into()]).is_err());
    }

    #[test]
    fn requires_isolated_loopback_fixture_for_smoke_mode() {
        assert!(LaunchOptions::parse(["--smoke-test".into()]).is_err());
        let options = LaunchOptions::parse([
            "--smoke-test".into(),
            "--url=http://127.0.0.1:54700/".into(),
            "--data-dir=/tmp/fde2e-smoke".into(),
        ])
        .unwrap();
        assert!(options.smoke);
        assert!(
            LaunchOptions::parse([
                "--smoke-test".into(),
                "--url=http://127.0.0.1:80@example.org/".into(),
                "--data-dir=/tmp/fde2e-smoke".into(),
            ])
            .is_err()
        );
    }
}
