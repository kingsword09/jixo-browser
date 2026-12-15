//! A local JMM frontend catalogue. The UI sees metadata only. Verified ZIP
//! contents are materialized on activation and owned by their CEF context.
use crate::{
    bundle::{ARCHIVE_LIMIT, Bundle, MIB, Manifest, valid_id},
    modules::WebApp,
    profile::ProfileName,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const DATABASE: &str = "local-apps.sqlite3";
pub type Catalog = BTreeMap<String, Entry>;
type Result<T> = std::result::Result<T, String>;

#[derive(Debug)]
pub enum Management {
    Install(PathBuf),
    Update(PathBuf),
    Remove(String),
    List,
}

#[derive(Clone)]
enum Source {
    Preview(Arc<Bundle>),
    Stored { database: PathBuf, revision: String },
}

#[derive(Clone)]
pub struct Entry {
    info: Manifest,
    source: Source,
}

impl Entry {
    pub fn preview(path: &Path) -> Result<Self> {
        let (info, _, archive) = Manifest::read(path)?;
        let source = Source::Preview(Arc::new(info.verify(&archive)?));
        Ok(Self { info, source })
    }
    pub fn app(&self) -> &WebApp {
        &self.info.app
    }
    pub fn installation(&self) -> Option<(&str, u64)> {
        matches!(self.source, Source::Stored { .. }).then_some((&self.info.digest, self.info.size))
    }
    pub fn host(&self) -> String {
        format!("www.{}", self.app().id)
    }
    pub fn origin(&self) -> String {
        format!("https://{}/", self.host())
    }

    pub fn profile(&self, parent: &ProfileName) -> ProfileName {
        let prefix = match &self.source {
            Source::Preview(_) => "local",
            Source::Stored { revision, .. } => revision,
        };
        ProfileName::new(
            &self.app().id,
            &format!("{prefix}:{}:{}", parent.key(), self.info.digest),
        )
        .expect("validated application ID and nonempty storage identity")
    }

    pub fn load(&self) -> Result<Arc<Bundle>> {
        let (database, revision) = match &self.source {
            Source::Preview(bundle) => return Ok(Arc::clone(bundle)),
            Source::Stored { database, revision } => (database, revision),
        };
        let db = read_only(database)?;
        let archive: Vec<u8> = db
            .query_row(
                "SELECT archive FROM applications
             WHERE id=?1 AND revision=?2 AND length(archive) BETWEEN 1 AND ?3",
                params![self.app().id, revision, ARCHIVE_LIMIT],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_error)?
            .ok_or("The application changed or was removed. Relaunch to refresh the catalogue.")?;
        self.info.verify(&archive).map(Arc::new)
    }
}

fn sql_error(e: rusqlite::Error) -> String {
    format!("Application store: {e}")
}
fn read_only(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(sql_error)
}

pub fn discover(directory: &Path) -> Result<Catalog> {
    let path = directory.join(DATABASE);
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(Catalog::new());
    }
    let db = read_only(&path)?;
    let mut sql = db
        .prepare(
            "SELECT id,revision,metadata FROM applications
         WHERE length(metadata) BETWEEN 1 AND ?1 ORDER BY id",
        )
        .map_err(sql_error)?;
    let records = sql
        .query_map([MIB], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })
        .map_err(sql_error)?;
    let mut apps = Catalog::new();
    for row in records {
        let (id, revision, bytes) = row.map_err(sql_error)?;
        let Ok(info) = Manifest::parse(&bytes) else {
            eprintln!("Ignoring invalid stored application manifest");
            continue;
        };
        if id != info.app.id
            || revision.len() != 32
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
        {
            eprintln!("Ignoring invalid stored application identity");
            continue;
        }
        apps.insert(
            id,
            Entry {
                info,
                source: Source::Stored {
                    database: path.clone(),
                    revision,
                },
            },
        );
    }
    Ok(apps)
}

// KMP versionHelper.kt compares numeric components, then component count.
fn version(text: &str) -> Result<Vec<i32>> {
    text.split('.')
        .map(|n| {
            n.parse::<i32>()
                .ok()
                .filter(|_| n.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| "Expected a dotted numeric application version".to_owned())
        })
        .collect()
}

impl Management {
    pub fn parse(arg: &str) -> Option<Self> {
        if arg == "--list-apps" {
            Some(Self::List)
        } else if let Some(path) = arg.strip_prefix("--install-manifest=") {
            Some(Self::Install(path.into()))
        } else if let Some(path) = arg.strip_prefix("--update-manifest=") {
            Some(Self::Update(path.into()))
        } else {
            arg.strip_prefix("--uninstall-app=")
                .map(|s| Self::Remove(s.into()))
        }
    }

    pub fn run(&self, directory: &Path) -> Result<String> {
        let path = directory.join(DATABASE);
        match self {
            Self::List => {
                let apps = discover(directory)?;
                let items: Vec<_> = apps
                    .values()
                    .map(|entry| {
                        let app = entry.app();
                        json!({"id":app.id,"name":app.name,"version":app.version})
                    })
                    .collect();
                Ok(serde_json::Value::Array(items).to_string())
            }
            Self::Remove(id) => {
                if !valid_id(id) || !path.is_file() {
                    return Err("Application is not installed".into());
                }
                let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
                    .map_err(sql_error)?;
                if db
                    .execute("DELETE FROM applications WHERE id=?1", [id])
                    .map_err(sql_error)?
                    != 1
                {
                    return Err("Application is not installed".into());
                }
                Ok(format!("Removed {id}"))
            }
            Self::Install(manifest) | Self::Update(manifest) => {
                let (info, metadata, archive) = Manifest::read(manifest)?;
                info.verify(&archive)?;
                let next = version(&info.app.version)?;
                let id = info.app.id.as_str();
                let update = matches!(self, Self::Update(_));
                if update && !path.is_file() {
                    return Err("Application is not installed".into());
                }
                std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
                let mut db = Connection::open(path).map_err(sql_error)?;
                let tx = db
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(sql_error)?;
                tx.execute_batch(
                    "CREATE TABLE IF NOT EXISTS applications(
                    id TEXT PRIMARY KEY NOT NULL, revision TEXT NOT NULL,
                    metadata BLOB NOT NULL, archive BLOB NOT NULL
                )",
                )
                .map_err(sql_error)?;
                let old: Option<Vec<u8>> = tx
                    .query_row(
                        "SELECT metadata FROM applications WHERE id=?1",
                        [id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(sql_error)?;
                match (old, update) {
                    (None, true) => return Err("Application is not installed".into()),
                    (Some(_), false) => return Err(
                        "Application already installed. Use --update-manifest for a newer version."
                            .into(),
                    ),
                    (Some(bytes), true) => {
                        let current = Manifest::parse(&bytes)?;
                        if current.app.id != id || next <= version(&current.app.version)? {
                            return Err("An update requires a newer application version".into());
                        }
                    }
                    (None, false) => {}
                }
                tx.execute(
                    "INSERT OR REPLACE INTO applications(id,revision,metadata,archive)
                            VALUES(?1,lower(hex(randomblob(16))),?2,?3)",
                    params![id, metadata, archive],
                )
                .map_err(sql_error)?;
                tx.commit().map_err(sql_error)?;
                Ok(format!(
                    "{} {id} {}",
                    if update { "Updated" } else { "Installed" },
                    info.app.version
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revisions_prevent_stale_late_opens_and_storage_reuse() {
        use sha2::{Digest, Sha256};
        use std::io::Write;
        let nonce = getrandom::u64().unwrap();
        let root = std::env::temp_dir().join(format!("fde2e-app-{nonce:016x}"));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("metadata.json");
        let id = "store.test.dweb";
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(
            "usr/www/index.html",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"frontend").unwrap();
        let data = zip.finish().unwrap().into_inner();
        std::fs::write(root.join("app.zip"), &data).unwrap();
        let metadata = json!({"id":id,"name":"Store test","version":"1.0","bundle_url":"./app.zip",
            "bundle_size":data.len(),"bundle_hash":format!("sha256:{:x}",Sha256::digest(&data))});
        std::fs::write(&path, metadata.to_string()).unwrap();
        let install = Management::Install(path.clone());
        install.run(&root).unwrap();
        let preview = Entry::preview(&path).unwrap();
        let first = discover(&root).unwrap().remove(id).unwrap();
        let parent = ProfileName::default();
        assert!(first.load().is_ok());
        assert_ne!(first.profile(&parent), preview.profile(&parent));
        assert_ne!(
            first.profile(&parent),
            first.profile(&ProfileName::browser("work").unwrap())
        );
        Management::Remove(id.into()).run(&root).unwrap();
        install.run(&root).unwrap();
        let second = discover(&root).unwrap().remove(id).unwrap();
        assert!(first.load().is_err());
        assert!(second.load().is_ok());
        assert_ne!(first.profile(&parent), second.profile(&parent));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn version_order_follows_kmp_components() {
        for (a, b) in [("1.0", "1"), ("1.10", "1.9"), ("2", "1.99.7")] {
            assert!(version(a).unwrap() > version(b).unwrap());
        }
        assert_eq!(version("1.01"), version("1.1"));
        for bad in ["", "1.", "1.-1", "1.2-rc1", "2147483648"] {
            assert!(version(bad).is_err());
        }
    }
}
