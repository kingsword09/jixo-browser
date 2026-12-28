use super::{Result, version};
use crate::bundle::{
    AppIcon, Asset, AssetSource, Bundle, Manifest, WEB_LIMIT, mime_type, valid_id,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SCHEMA_VERSION: i64 = 1;
pub(crate) const CHUNK_SIZE: usize = 1024 * 1024;
const STAGING_EXPIRY: i64 = 600;
const STORE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS app_store_meta(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    schema_version INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS apps(
    app_id TEXT PRIMARY KEY NOT NULL,
    active_revision TEXT,
    state TEXT NOT NULL CHECK(state IN ('active','removed')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY(app_id, active_revision)
        REFERENCES app_revisions(app_id, revision)
        DEFERRABLE INITIALLY DEFERRED
);
CREATE TABLE IF NOT EXISTS app_revisions(
    app_id TEXT NOT NULL,
    revision TEXT NOT NULL,
    version TEXT NOT NULL,
    metadata BLOB NOT NULL,
    package_digest TEXT NOT NULL,
    package_size INTEGER NOT NULL CHECK(package_size > 0),
    icon_mime TEXT,
    icon_data BLOB,
    state TEXT NOT NULL CHECK(state IN ('active','retained')),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(app_id, revision),
    FOREIGN KEY(app_id) REFERENCES apps(app_id)
);
CREATE TABLE IF NOT EXISTS revision_files(
    app_id TEXT NOT NULL,
    revision TEXT NOT NULL,
    path TEXT NOT NULL,
    mime TEXT NOT NULL,
    file_size INTEGER NOT NULL CHECK(file_size >= 0),
    file_digest TEXT NOT NULL,
    PRIMARY KEY(app_id, revision, path),
    FOREIGN KEY(app_id, revision)
        REFERENCES app_revisions(app_id, revision) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS asset_chunks(
    digest TEXT PRIMARY KEY NOT NULL CHECK(length(digest)=64),
    byte_size INTEGER NOT NULL CHECK(byte_size > 0 AND byte_size <= 1048576),
    data BLOB NOT NULL,
    CHECK(length(data)=byte_size)
);
CREATE TABLE IF NOT EXISTS file_chunks(
    app_id TEXT NOT NULL,
    revision TEXT NOT NULL,
    path TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
    chunk_digest TEXT NOT NULL,
    chunk_size INTEGER NOT NULL CHECK(chunk_size > 0 AND chunk_size <= 1048576),
    PRIMARY KEY(app_id, revision, path, ordinal),
    FOREIGN KEY(app_id, revision, path)
        REFERENCES revision_files(app_id, revision, path) ON DELETE CASCADE,
    FOREIGN KEY(chunk_digest) REFERENCES asset_chunks(digest)
);
CREATE TABLE IF NOT EXISTS install_transactions(
    transaction_id TEXT PRIMARY KEY NOT NULL,
    app_id TEXT NOT NULL,
    expected_revision TEXT,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS staged_chunks(
    transaction_id TEXT NOT NULL,
    digest TEXT NOT NULL,
    PRIMARY KEY(transaction_id, digest),
    FOREIGN KEY(transaction_id)
        REFERENCES install_transactions(transaction_id) ON DELETE CASCADE,
    FOREIGN KEY(digest) REFERENCES asset_chunks(digest)
);
CREATE INDEX IF NOT EXISTS revision_files_digest ON revision_files(file_digest);
CREATE INDEX IF NOT EXISTS file_chunks_digest ON file_chunks(chunk_digest);
";

#[derive(Clone)]
pub(crate) struct AppStore {
    path: PathBuf,
}

struct StoredAssets {
    path: PathBuf,
    app_id: String,
    revision: String,
}

struct StagedFile {
    path: String,
    mime: &'static str,
    data: Arc<Vec<u8>>,
    digest: String,
    chunks: Vec<String>,
}

struct RevisionCommit {
    metadata: Vec<u8>,
    icon: Option<AppIcon>,
    files: Vec<StagedFile>,
    transaction_id: String,
    expected_revision: Option<String>,
    update: bool,
}

impl AppStore {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let existed = path.exists();
        if existed {
            let inspection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(sql_error)?;
            configure_connection(&inspection)?;
            let version: i64 = inspection
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .map_err(sql_error)?;
            if version == 0 && has_table(&inspection, "applications")? {
                return Err("This profile contains the unsupported archive-BLOB application store. The database was not modified.".into());
            }
            if version == 0 && has_non_system_tables(&inspection)? {
                return Err("This profile contains an unsupported application database schema. The database was not modified.".into());
            }
            if version != 0 && version != SCHEMA_VERSION {
                return Err(format!(
                    "Unsupported application store schema version {version}. The database was not modified."
                ));
            }
            if version == SCHEMA_VERSION {
                let marker: i64 = inspection
                    .query_row(
                        "SELECT schema_version FROM app_store_meta WHERE singleton=1",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(sql_error)?;
                if marker != SCHEMA_VERSION {
                    return Err("The application store schema marker is invalid.".into());
                }
            }
        } else {
            let parent = path
                .parent()
                .ok_or("The application store has no parent directory.")?;
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut db = Connection::open(path).map_err(sql_error)?;
        configure_write_connection(&db)?;
        let version: i64 = db
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(sql_error)?;
        if version == 0 {
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(sql_error)?;
            tx.execute_batch(STORE_SCHEMA).map_err(sql_error)?;
            tx.execute(
                "INSERT INTO app_store_meta(singleton,schema_version) VALUES(1,?1)",
                [SCHEMA_VERSION],
            )
            .map_err(sql_error)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)
                .map_err(sql_error)?;
            tx.commit().map_err(sql_error)?;
        }
        recover_staging(&mut db)?;
        Ok(Self {
            path: path.to_owned(),
        })
    }

    fn read_connection(&self) -> Result<Connection> {
        let db = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(sql_error)?;
        configure_connection(&db)?;
        Ok(db)
    }

    fn write_connection(&self) -> Result<Connection> {
        let db = Connection::open(&self.path).map_err(sql_error)?;
        configure_write_connection(&db)?;
        Ok(db)
    }

    pub(crate) fn discover(&self) -> Result<Vec<(String, String, Manifest)>> {
        let db = self.read_connection()?;
        let mut statement = db
            .prepare(
                "SELECT a.app_id,a.active_revision,r.metadata
                 FROM apps a JOIN app_revisions r
                   ON r.app_id=a.app_id AND r.revision=a.active_revision
                 WHERE a.state='active' AND r.state='active'
                 ORDER BY a.app_id",
            )
            .map_err(sql_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                ))
            })
            .map_err(sql_error)?;
        let mut result = Vec::new();
        for row in rows {
            let (id, revision, metadata) = row.map_err(sql_error)?;
            let info = Manifest::parse(&metadata)?;
            if id != info.app.id || !valid_revision(&revision) {
                return Err("The application store contains an invalid active revision.".into());
            }
            result.push((id, revision, info));
        }
        Ok(result)
    }

    pub(crate) fn load(&self, info: &Manifest, revision: &str) -> Result<Arc<Bundle>> {
        let db = self.read_connection()?;
        let icon: (Option<String>, Option<Vec<u8>>) = db
            .query_row(
                "SELECT r.icon_mime,r.icon_data FROM apps a JOIN app_revisions r
                   ON r.app_id=a.app_id AND r.revision=a.active_revision
                 WHERE a.app_id=?1 AND a.active_revision=?2
                   AND a.state='active' AND r.state='active'",
                params![info.app.id, revision],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(sql_error)?
            .ok_or("The application changed or was removed. Relaunch to refresh the catalogue.")?;
        let icon = icon.0.zip(icon.1).and_then(|(mime, bytes)| {
            icon_mime(&mime).map(|mime| AppIcon {
                mime,
                bytes: Arc::new(bytes),
            })
        });
        let source: Arc<dyn AssetSource> = Arc::new(StoredAssets {
            path: self.path.clone(),
            app_id: info.app.id.clone(),
            revision: revision.to_owned(),
        });
        Ok(Arc::new(Bundle::stored(
            format!("www.{}", info.app.id),
            icon,
            source,
        )))
    }

    pub(crate) fn activate(
        &self,
        info: &Manifest,
        metadata: Vec<u8>,
        bundle: Bundle,
        expected: Option<&str>,
        update: bool,
    ) -> Result<()> {
        let content = bundle
            .take_assets()
            .ok_or("An installed revision cannot be staged from stored assets.")?;
        let staged_files = stage_files(content.assets)?;
        let transaction_id = random_id()?;
        let now = now()?;
        let expected_revision = {
            let mut db = self.write_connection()?;
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(sql_error)?;
            let current: Option<(String, String)> = tx
                .query_row(
                    "SELECT a.active_revision,r.version FROM apps a JOIN app_revisions r
                       ON r.app_id=a.app_id AND r.revision=a.active_revision
                     WHERE a.app_id=?1 AND a.state='active' AND r.state='active'",
                    [&info.app.id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(sql_error)?;
            if update != current.is_some() {
                return Err(if update {
                    "Application is not installed".into()
                } else {
                    "Application already installed. Use --update-manifest for a newer version."
                        .into()
                });
            }
            if let Some((revision, old_version)) = &current {
                if expected.is_some_and(|value| value != revision) {
                    return Err("The active revision changed after review.".into());
                }
                if version(&info.app.version)? <= version(old_version)? {
                    return Err("An update requires a newer application version".into());
                }
            }
            let expected_revision = current.map(|(revision, _)| revision);
            tx.execute(
                "INSERT INTO install_transactions(transaction_id,app_id,expected_revision,updated_at)
                 VALUES(?1,?2,?3,?4)",
                params![transaction_id, info.app.id, expected_revision, now],
            )
            .map_err(sql_error)?;
            tx.commit().map_err(sql_error)?;
            expected_revision
        };
        if let Err(error) = self.stage_chunks(&transaction_id, &staged_files) {
            let _ = self.discard_staging(&transaction_id);
            return Err(error);
        }
        let cleanup_id = transaction_id.clone();
        let result = self.commit_revision(
            info,
            RevisionCommit {
                metadata,
                icon: content.icon,
                files: staged_files,
                transaction_id,
                expected_revision,
                update,
            },
        );
        if result.is_err() {
            let _ = self.discard_staging(&cleanup_id);
        }
        result
    }

    fn stage_chunks(&self, transaction_id: &str, files: &[StagedFile]) -> Result<()> {
        let mut db = self.write_connection()?;
        for file in files {
            for (ordinal, (digest, chunk)) in file
                .chunks
                .iter()
                .zip(file.data.chunks(CHUNK_SIZE))
                .enumerate()
            {
                let tx = db
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(sql_error)?;
                tx.execute(
                    "INSERT OR IGNORE INTO asset_chunks(digest,byte_size,data) VALUES(?1,?2,?3)",
                    params![digest, chunk.len() as i64, chunk],
                )
                .map_err(sql_error)?;
                let existing: Vec<u8> = tx
                    .query_row(
                        "SELECT data FROM asset_chunks WHERE digest=?1",
                        [digest],
                        |row| row.get(0),
                    )
                    .map_err(sql_error)?;
                if existing.as_slice() != chunk {
                    return Err(
                        "A content-addressed chunk failed its digest collision check.".into(),
                    );
                }
                tx.execute(
                    "INSERT OR IGNORE INTO staged_chunks(transaction_id,digest) VALUES(?1,?2)",
                    params![transaction_id, digest],
                )
                .map_err(sql_error)?;
                if ordinal % 8 == 7 {
                    tx.execute(
                        "UPDATE install_transactions SET updated_at=?2 WHERE transaction_id=?1",
                        params![transaction_id, now()?],
                    )
                    .map_err(sql_error)?;
                }
                tx.commit().map_err(sql_error)?;
            }
        }
        Ok(())
    }

    fn commit_revision(&self, info: &Manifest, staged: RevisionCommit) -> Result<()> {
        let RevisionCommit {
            metadata,
            icon,
            files,
            transaction_id,
            expected_revision,
            update,
        } = staged;
        let expected = expected_revision.as_deref();
        let revision = random_id()?;
        let created_at = now()?;
        let mut db = self.write_connection()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let transaction_expected: Option<String> = tx
            .query_row(
                "SELECT expected_revision FROM install_transactions
                 WHERE transaction_id=?1 AND app_id=?2",
                params![transaction_id, info.app.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_error)?
            .ok_or("The application staging transaction is unavailable.")?;
        if transaction_expected.as_deref() != expected {
            return Err("The staging transaction has a different expected revision.".into());
        }
        let current: Option<String> = tx
            .query_row(
                "SELECT active_revision FROM apps WHERE app_id=?1 AND state='active'",
                [&info.app.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_error)?;
        if current.as_deref() != expected || update != current.is_some() {
            return Err("The active revision changed while the package was staged.".into());
        }
        if current.is_none() {
            tx.execute(
                "INSERT INTO apps(app_id,active_revision,state,created_at,updated_at)
                 VALUES(?1,NULL,'removed',?2,?2)
                 ON CONFLICT(app_id) DO NOTHING",
                params![info.app.id, created_at],
            )
            .map_err(sql_error)?;
        }
        if let Some(previous) = current.as_deref() {
            tx.execute(
                "UPDATE app_revisions SET state='retained' WHERE app_id=?1 AND revision=?2 AND state='active'",
                params![info.app.id, previous],
            )
            .map_err(sql_error)?;
        }
        let (icon_mime_value, icon_bytes): (Option<&str>, Option<&[u8]>) = icon
            .as_ref()
            .map(|value| (Some(value.mime), Some(value.bytes.as_slice())))
            .unwrap_or((None, None));
        tx.execute(
            "INSERT INTO app_revisions(
                 app_id,revision,version,metadata,package_digest,package_size,icon_mime,icon_data,state,created_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'active',?9)",
            params![
                info.app.id,
                revision,
                info.app.version,
                metadata,
                info.digest,
                info.size as i64,
                icon_mime_value,
                icon_bytes,
                created_at
            ],
        )
        .map_err(sql_error)?;
        for file in &files {
            tx.execute(
                "INSERT INTO revision_files(app_id,revision,path,mime,file_size,file_digest)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    info.app.id,
                    revision,
                    file.path,
                    file.mime,
                    file.data.len() as i64,
                    file.digest
                ],
            )
            .map_err(sql_error)?;
            for (ordinal, digest) in file.chunks.iter().enumerate() {
                let size = file
                    .data
                    .chunks(CHUNK_SIZE)
                    .nth(ordinal)
                    .map_or(0, <[u8]>::len);
                tx.execute(
                    "INSERT INTO file_chunks(app_id,revision,path,ordinal,chunk_digest,chunk_size)
                     VALUES(?1,?2,?3,?4,?5,?6)",
                    params![
                        info.app.id,
                        revision,
                        file.path,
                        ordinal as i64,
                        digest,
                        size as i64
                    ],
                )
                .map_err(sql_error)?;
            }
        }
        if tx
            .execute(
                "UPDATE apps SET active_revision=?2,state='active',updated_at=?3
             WHERE app_id=?1 AND active_revision IS ?4",
                params![info.app.id, revision, created_at, expected],
            )
            .map_err(sql_error)?
            != 1
        {
            return Err("The active revision changed before activation.".into());
        }
        tx.execute(
            "DELETE FROM install_transactions WHERE transaction_id=?1",
            [transaction_id],
        )
        .map_err(sql_error)?;
        tx.commit().map_err(sql_error)
    }

    fn discard_staging(&self, transaction_id: &str) -> Result<()> {
        let mut db = self.write_connection()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        tx.execute(
            "DELETE FROM install_transactions WHERE transaction_id=?1",
            [transaction_id],
        )
        .map_err(sql_error)?;
        tx.execute(
            "DELETE FROM asset_chunks
             WHERE digest NOT IN (SELECT chunk_digest FROM file_chunks)
               AND digest NOT IN (SELECT digest FROM staged_chunks)",
            [],
        )
        .map_err(sql_error)?;
        tx.commit().map_err(sql_error)
    }

    pub(crate) fn remove(&self, id: &str, expected: Option<&str>) -> Result<()> {
        if !valid_id(id) {
            return Err("Application is not installed".into());
        }
        let mut db = self.write_connection()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let current: Option<String> = tx
            .query_row(
                "SELECT active_revision FROM apps WHERE app_id=?1 AND state='active'",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_error)?;
        let Some(current) = current else {
            return Err("Application is not installed".into());
        };
        if expected.is_some_and(|revision| revision != current) {
            return Err("Application is not installed".into());
        }
        tx.execute(
            "UPDATE app_revisions SET state='retained' WHERE app_id=?1 AND revision=?2 AND state='active'",
            params![id, current],
        )
        .map_err(sql_error)?;
        tx.execute(
            "UPDATE apps SET active_revision=NULL,state='removed',updated_at=?2
             WHERE app_id=?1 AND active_revision=?3",
            params![id, now()?, current],
        )
        .map_err(sql_error)?;
        tx.commit().map_err(sql_error)
    }
}

impl AssetSource for StoredAssets {
    fn resource(&self, path: &str, head: bool, range: &str) -> Asset {
        self.read_resource(path, head, range)
            .unwrap_or_else(|error| {
                eprintln!("Application asset read failed: {error}");
                Asset::document(500, "text/plain", Vec::new())
            })
    }
}

impl StoredAssets {
    fn read_resource(&self, path: &str, head: bool, raw_range: &str) -> Result<Asset> {
        let db = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(sql_error)?;
        configure_connection(&db)?;
        let file: Option<(String, i64, String)> = db
            .query_row(
                "SELECT f.mime,f.file_size,f.file_digest
                 FROM revision_files f JOIN app_revisions r
                   ON r.app_id=f.app_id AND r.revision=f.revision
                 WHERE f.app_id=?1 AND f.revision=?2 AND f.path=?3
                   AND r.state IN ('active','retained')",
                params![self.app_id, self.revision, path],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(sql_error)?;
        let Some((stored_mime, size, file_digest)) = file else {
            return Ok(Asset::document(404, "text/plain", Vec::new()));
        };
        if size < 0
            || size as u64 > WEB_LIMIT
            || stored_mime != mime_type(path)
            || !valid_digest(&file_digest)
        {
            return Err("Invalid file index".into());
        }
        let total = size as usize;
        let plan = Asset::range(total, head, raw_range);
        let mut bytes = Vec::with_capacity(plan.span.len());
        if !head && plan.status != 416 && !plan.span.is_empty() {
            let first = plan.span.start / CHUNK_SIZE;
            let last = (plan.span.end - 1) / CHUNK_SIZE;
            let mut statement = db
                .prepare(
                    "SELECT fc.ordinal,fc.chunk_digest,fc.chunk_size,c.byte_size,c.data
                     FROM file_chunks fc JOIN asset_chunks c ON c.digest=fc.chunk_digest
                     WHERE fc.app_id=?1 AND fc.revision=?2 AND fc.path=?3
                       AND fc.ordinal BETWEEN ?4 AND ?5 ORDER BY fc.ordinal",
                )
                .map_err(sql_error)?;
            let rows = statement
                .query_map(
                    params![self.app_id, self.revision, path, first as i64, last as i64],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                            row.get::<_, Vec<u8>>(4)?,
                        ))
                    },
                )
                .map_err(sql_error)?;
            let mut chunks = 0;
            for row in rows {
                let (ordinal, digest, file_chunk_size, stored_size, data) =
                    row.map_err(sql_error)?;
                let offset = usize::try_from(ordinal)
                    .ok()
                    .and_then(|value| value.checked_mul(CHUNK_SIZE))
                    .ok_or("Invalid file chunk ordinal")?;
                let expected_size = total.saturating_sub(offset).min(CHUNK_SIZE);
                if ordinal < 0
                    || offset >= total
                    || file_chunk_size != stored_size
                    || file_chunk_size != expected_size as i64
                    || file_chunk_size as usize != data.len()
                    || format!("{:x}", Sha256::digest(&data)) != digest
                {
                    return Err("A content-addressed chunk failed validation".into());
                }
                let start = plan.span.start.saturating_sub(offset).min(data.len());
                let end = plan.span.end.saturating_sub(offset).min(data.len());
                if end > start {
                    bytes.extend_from_slice(&data[start..end]);
                }
                chunks += 1;
            }
            if chunks != last - first + 1 || bytes.len() != plan.span.len() {
                return Err("The application file index is incomplete".into());
            }
        }
        if !head && plan.status == 200 && format!("{:x}", Sha256::digest(&bytes)) != file_digest {
            return Err("The application file digest failed validation".into());
        }
        Ok(Asset::selected(mime_type(path), plan, bytes))
    }
}

fn stage_files(assets: std::collections::HashMap<String, Arc<Vec<u8>>>) -> Result<Vec<StagedFile>> {
    let mut files = assets
        .into_iter()
        .map(|(path, data)| StagedFile {
            mime: crate::bundle::mime_type(&path),
            digest: format!("{:x}", Sha256::digest(&*data)),
            chunks: data
                .chunks(CHUNK_SIZE)
                .map(|chunk| format!("{:x}", Sha256::digest(chunk)))
                .collect(),
            path,
            data,
        })
        .collect::<Vec<_>>();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    if files.is_empty() {
        return Err("The staged application has no web assets.".into());
    }
    Ok(files)
}

fn configure_connection(db: &Connection) -> Result<()> {
    db.busy_timeout(Duration::from_secs(5)).map_err(sql_error)?;
    db.pragma_update(None, "foreign_keys", "ON")
        .map_err(sql_error)?;
    Ok(())
}

fn configure_write_connection(db: &Connection) -> Result<()> {
    configure_connection(db)?;
    db.pragma_update(None, "journal_mode", "WAL")
        .map_err(sql_error)?;
    db.pragma_update(None, "synchronous", "FULL")
        .map_err(sql_error)?;
    db.pragma_update(None, "trusted_schema", "OFF")
        .map_err(sql_error)?;
    Ok(())
}

fn recover_staging(db: &mut Connection) -> Result<()> {
    let cutoff = now()?.saturating_sub(STAGING_EXPIRY);
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM install_transactions WHERE updated_at < ?1",
        [cutoff],
    )
    .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM asset_chunks
         WHERE digest NOT IN (SELECT chunk_digest FROM file_chunks)
           AND digest NOT IN (SELECT digest FROM staged_chunks)",
        [],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)
}

fn has_table(db: &Connection, name: &str) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
        [name],
        |row| row.get(0),
    )
    .map_err(sql_error)
}

fn has_non_system_tables(db: &Connection) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%')",
        [],
        |row| row.get(0),
    )
    .map_err(sql_error)
}

fn icon_mime(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("image/png"),
        "image/jpeg" => Some("image/jpeg"),
        "image/gif" => Some("image/gif"),
        "image/webp" => Some("image/webp"),
        "image/x-icon" => Some("image/x-icon"),
        "image/svg+xml" => Some("image/svg+xml"),
        _ => None,
    }
}

fn now() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs().min(i64::MAX as u64) as i64)
        .map_err(|error| error.to_string())
}

fn random_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn valid_revision(revision: &str) -> bool {
    revision.len() == 32 && revision.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn sql_error(error: rusqlite::Error) -> String {
    format!("Application store: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn root(name: &str) -> PathBuf {
        let nonce = getrandom::u64().unwrap();
        let root = std::env::temp_dir().join(format!("jixo-app-store-{name}-{nonce:016x}"));
        std::fs::create_dir(&root).unwrap();
        root
    }

    fn package(id: &str, version: &str, files: &[(&str, &[u8])]) -> (Manifest, Vec<u8>, Bundle) {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (path, bytes) in files {
            writer
                .start_file(format!("usr/www/{path}"), SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        let archive = writer.finish().unwrap().into_inner();
        let metadata = json!({
            "id": id,
            "name": "Store test",
            "version": version,
            "bundle_url": "./app.zip",
            "bundle_size": archive.len(),
            "bundle_hash": format!("sha256:{:x}", Sha256::digest(&archive))
        })
        .to_string()
        .into_bytes();
        let info = Manifest::parse(&metadata).unwrap();
        let bundle = info.verify(&archive).unwrap();
        (info, metadata, bundle)
    }

    #[test]
    fn stores_deduplicated_chunks_and_serves_only_the_requested_range() {
        let root = root("chunks");
        let store = AppStore::open(&root.join("apps.sqlite3")).unwrap();
        let first = vec![b'A'; CHUNK_SIZE];
        let second = vec![b'B'; CHUNK_SIZE];
        let last = vec![b'C'; 37];
        let mut payload = first.clone();
        payload.extend_from_slice(&second);
        payload.extend_from_slice(&last);
        let (info, metadata, bundle) = package(
            "chunks.test.dweb",
            "1.0",
            &[
                ("index.html", b"version one"),
                ("payload.bin", &payload),
                ("duplicate.bin", &first),
            ],
        );
        store
            .activate(&info, metadata, bundle, None, false)
            .unwrap();
        let db = Connection::open(store.path.as_path()).unwrap();
        let chunk_count: i64 = db
            .query_row("SELECT count(*) FROM asset_chunks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(chunk_count, 4);
        let file_chunk_count: i64 = db
            .query_row("SELECT count(*) FROM file_chunks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(file_chunk_count, 5);
        let (_, revision, installed) = store.discover().unwrap().remove(0);
        let installed = store.load(&installed, &revision).unwrap();
        let range = installed.ranged_resource(
            "GET",
            "https://www.chunks.test.dweb/payload.bin",
            &format!("bytes={}-{}", CHUNK_SIZE - 2, CHUNK_SIZE + 4),
        );
        assert_eq!(range.status, 206);
        assert_eq!(
            range.content_range.as_deref(),
            Some("bytes 1048574-1048580/2097189")
        );
        assert_eq!(range.body(), b"AABBBBB");
        let empty = Asset::selected(
            "application/octet-stream",
            Asset::range(0, false, ""),
            Vec::new(),
        );
        assert_eq!(empty.status, 200);
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retains_loaded_revisions_and_rejects_corrupted_requested_chunks() {
        let root = root("revisions");
        let store = AppStore::open(&root.join("apps.sqlite3")).unwrap();
        let mut payload = vec![b'A'; CHUNK_SIZE];
        payload.extend(vec![b'B'; CHUNK_SIZE]);
        let (first_info, first_metadata, first_bundle) = package(
            "revision.test.dweb",
            "1.0",
            &[("index.html", b"version one"), ("payload.bin", &payload)],
        );
        store
            .activate(&first_info, first_metadata, first_bundle, None, false)
            .unwrap();
        let (_, first_revision, first_manifest) = store.discover().unwrap().remove(0);
        let old_reader = store.load(&first_manifest, &first_revision).unwrap();
        let (next_info, next_metadata, next_bundle) = package(
            "revision.test.dweb",
            "2.0",
            &[("index.html", b"version two"), ("payload.bin", &payload)],
        );
        store
            .activate(
                &next_info,
                next_metadata.clone(),
                next_bundle,
                Some(&first_revision),
                true,
            )
            .unwrap();
        assert!(store.load(&first_manifest, &first_revision).is_err());
        let old_page = old_reader.resource("GET", "https://www.revision.test.dweb/");
        assert_eq!(old_page.body(), b"version one");
        let (_, active_revision, active_info) = store.discover().unwrap().remove(0);
        assert_ne!(active_revision, first_revision);
        assert_eq!(active_info.app.version, "2.0");
        assert!(
            store
                .activate(
                    &next_info,
                    next_metadata,
                    next_info
                        .verify(&package_archive(&next_info, "2.0", &payload))
                        .unwrap(),
                    Some(&first_revision),
                    true,
                )
                .is_err()
        );
        let db = Connection::open(store.path.as_path()).unwrap();
        let second_digest = format!("{:x}", Sha256::digest(vec![b'B'; CHUNK_SIZE]));
        db.execute(
            "UPDATE asset_chunks SET data=?1 WHERE digest=?2",
            params![vec![b'Z'; CHUNK_SIZE], second_digest],
        )
        .unwrap();
        let active = store.load(&active_info, &active_revision).unwrap();
        let unaffected = active.ranged_resource(
            "GET",
            "https://www.revision.test.dweb/payload.bin",
            "bytes=0-3",
        );
        assert_eq!(unaffected.body(), b"AAAA");
        let corrupted = active.ranged_resource(
            "GET",
            "https://www.revision.test.dweb/payload.bin",
            &format!("bytes={}-{}", CHUNK_SIZE, CHUNK_SIZE + 3),
        );
        assert_eq!(corrupted.status, 500);
        assert!(corrupted.body().is_empty());
        store
            .remove("revision.test.dweb", Some(&active_revision))
            .unwrap();
        assert!(store.discover().unwrap().is_empty());
        let still_open = old_reader.resource("GET", "https://www.revision.test.dweb/");
        assert_eq!(still_open.body(), b"version one");
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }

    fn package_archive(info: &Manifest, version: &str, payload: &[u8]) -> Vec<u8> {
        let (_, _, bundle) = package(
            &info.app.id,
            version,
            &[("index.html", b"version two"), ("payload.bin", payload)],
        );
        drop(bundle);
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer
            .start_file("usr/www/index.html", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"version two").unwrap();
        writer
            .start_file("usr/www/payload.bin", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(payload).unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn refuses_legacy_schema_without_changing_the_database() {
        let root = root("legacy");
        let path = root.join("apps.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE applications(id TEXT PRIMARY KEY,revision TEXT,metadata BLOB,archive BLOB);
             INSERT INTO applications VALUES('old.test.dweb','abc',x'7b7d',x'010203');",
        )
        .unwrap();
        drop(db);
        let before = std::fs::read(&path).unwrap();
        let error = match AppStore::open(&path) {
            Ok(_) => panic!("legacy store was accepted"),
            Err(error) => error,
        };
        let after = std::fs::read(&path).unwrap();
        assert!(error.contains("unsupported archive-BLOB"));
        assert_eq!(before, after);
        std::fs::remove_dir_all(root).unwrap();
    }
}
