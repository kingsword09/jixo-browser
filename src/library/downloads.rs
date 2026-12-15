use super::{Library, Result};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Choosing,
    Running,
    Paused,
    Complete,
    Canceled,
    Interrupted,
}

impl Status {
    pub fn active(self) -> bool {
        matches!(self, Self::Choosing | Self::Running | Self::Paused)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Choosing => "选择保存位置",
            Self::Running => "正在下载",
            Self::Paused => "已暂停",
            Self::Complete => "已完成",
            Self::Canceled => "已取消",
            Self::Interrupted => "已中断",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Choosing => "choosing",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Complete => "complete",
            Self::Canceled => "canceled",
            Self::Interrupted => "interrupted",
        }
    }
    fn from_key(value: &str) -> Self {
        match value {
            "choosing" => Self::Choosing,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "complete" => Self::Complete,
            "canceled" => Self::Canceled,
            _ => Self::Interrupted,
        }
    }
}

pub struct Download {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub received: i64,
    pub total: i64,
    pub status: Status,
    pub mime: String,
}

pub(super) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS downloads (
            id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL,mime TEXT NOT NULL,
            path TEXT NOT NULL DEFAULT '',received INTEGER NOT NULL DEFAULT 0,
            total INTEGER NOT NULL DEFAULT 0,status TEXT NOT NULL DEFAULT 'choosing'
        );
        UPDATE downloads SET status='interrupted' WHERE status IN ('running','choosing','paused');
    ",
    )
}

impl Library {
    pub fn begin_download(&self, name: &str, mime: &str, total: i64) -> Result<i64> {
        let db = self.connection();
        db.execute(
            "INSERT INTO downloads(name,mime,total) VALUES(?,?,?)",
            params![name, mime, total],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn update_download(
        &self,
        id: i64,
        status: Status,
        received: i64,
        total: i64,
        path: &str,
    ) -> Result<()> {
        self.connection().execute("UPDATE downloads SET status=?,received=?,total=?,path=? WHERE id=? AND status IN ('choosing','running','paused')",
            params![status.key(),received,total,path,id])?;
        Ok(())
    }

    pub fn latest_download(&self) -> Result<Option<(i64, Status)>> {
        self.connection()
            .query_row(
                "SELECT id,status FROM downloads ORDER BY id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, Status::from_key(&row.get::<_, String>(1)?))),
            )
            .optional()
    }

    pub(super) fn downloads(&self) -> Result<Vec<Download>> {
        let db = self.connection();
        let mut query = db.prepare(
            "SELECT id,name,mime,path,received,total,status FROM downloads ORDER BY id DESC",
        )?;
        query
            .query_map([], |row| {
                Ok(Download {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    mime: row.get(2)?,
                    path: row.get(3)?,
                    received: row.get(4)?,
                    total: row.get(5)?,
                    status: Status::from_key(&row.get::<_, String>(6)?),
                })
            })?
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Change, Page, tests::fixture};

    #[test]
    fn interrupted_after_restart_and_record_removal_does_not_delete_files() {
        let (profile, lib) = fixture();
        let file = profile.join("existing.txt");
        std::fs::write(&file, "original").unwrap();
        let first = lib.begin_download("existing.txt", "text/plain", 8).unwrap();
        lib.update_download(first, Status::Complete, 8, 8, file.to_str().unwrap())
            .unwrap();
        lib.update_download(first, Status::Running, 4, 8, "")
            .unwrap();
        assert_eq!(
            lib.latest_download().unwrap(),
            Some((first, Status::Complete))
        );
        let second = lib.begin_download("next", "image/png", 1024).unwrap();
        lib.update_download(second, Status::Paused, 16, 1024, "")
            .unwrap();
        lib.apply(Change::RemoveDownload(second)).unwrap();
        assert_eq!(
            lib.latest_download().unwrap(),
            Some((second, Status::Paused))
        );
        drop(lib);
        let lib = Library::open(&profile).unwrap();
        assert_eq!(
            lib.latest_download().unwrap(),
            Some((second, Status::Interrupted))
        );
        lib.apply(Change::RemoveDownload(first)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "original");
        let page = lib
            .render(&lib.document(Page::Downloads.address()))
            .unwrap()
            .unwrap();
        assert!(!page.contains("existing.txt"));
        assert!(page.contains("已中断"));
        drop(lib);
        std::fs::remove_dir_all(profile).unwrap();
    }
}
