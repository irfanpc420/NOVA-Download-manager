use rusqlite::{params, Connection};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize)]
pub struct DownloadRecord {
    pub id: String,
    pub url: String,
    pub destination: String,
    pub state: String,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub error: Option<String>,
    pub created_at: String,
}

fn connection(app: &AppHandle) -> Result<Connection, String> {
    let mut directory = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    directory.push("nova-downloads.sqlite3");
    let db = Connection::open(directory).map_err(|e| e.to_string())?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS downloads (
           id TEXT PRIMARY KEY NOT NULL,
           url TEXT NOT NULL,
           destination TEXT NOT NULL,
           state TEXT NOT NULL,
           received_bytes INTEGER NOT NULL DEFAULT 0,
           total_bytes INTEGER,
           error TEXT,
           created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
         );",
    )
    .map_err(|e| e.to_string())?;
    Ok(db)
}

impl DownloadRecord {
    /// A record to insert/update in history. `created_at` is always the
    /// database default on write, so it stays empty here and is only filled
    /// when a row is read back.
    pub fn new(
        id: String,
        url: String,
        destination: String,
        state: String,
        received_bytes: u64,
        total_bytes: Option<u64>,
        error: Option<String>,
    ) -> Self {
        Self {
            id,
            url,
            destination,
            state,
            received_bytes,
            total_bytes,
            error,
            created_at: String::new(),
        }
    }
}

pub fn upsert(app: &AppHandle, record: &DownloadRecord) -> Result<(), String> {
    let db = connection(app)?;
    db.execute(
        "INSERT INTO downloads (id,url,destination,state,received_bytes,total_bytes,error)
         VALUES (?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(id) DO UPDATE SET
           url=excluded.url, destination=excluded.destination, state=excluded.state,
           received_bytes=excluded.received_bytes, total_bytes=excluded.total_bytes, error=excluded.error",
        params![
            record.id,
            record.url,
            record.destination,
            record.state,
            record.received_bytes as i64,
            record.total_bytes.map(|v| v as i64),
            record.error
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list(app: &AppHandle) -> Result<Vec<DownloadRecord>, String> {
    let db = connection(app)?;
    db.execute(
        "UPDATE downloads SET state='interrupted', error='Application exited before transfer completed'
         WHERE state IN ('running','queued')", [],
    ).map_err(|e| e.to_string())?;
    let mut statement = db
        .prepare(
            "SELECT id,url,destination,state,received_bytes,total_bytes,error,created_at
         FROM downloads ORDER BY created_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(DownloadRecord {
                id: row.get(0)?,
                url: row.get(1)?,
                destination: row.get(2)?,
                state: row.get(3)?,
                received_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                total_bytes: row.get::<_, Option<i64>>(5)?.map(|v| v.max(0) as u64),
                error: row.get(6)?,
                created_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub fn get(app: &AppHandle, id: &str) -> Result<DownloadRecord, String> {
    let db = connection(app)?;
    db.query_row(
        "SELECT id,url,destination,state,received_bytes,total_bytes,error,created_at
         FROM downloads WHERE id=?1",
        [id],
        |row| {
            Ok(DownloadRecord {
                id: row.get(0)?,
                url: row.get(1)?,
                destination: row.get(2)?,
                state: row.get(3)?,
                received_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                total_bytes: row.get::<_, Option<i64>>(5)?.map(|v| v.max(0) as u64),
                error: row.get(6)?,
                created_at: row.get(7)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

pub fn delete(app: &AppHandle, id: &str) -> Result<(), String> {
    connection(app)?
        .execute("DELETE FROM downloads WHERE id=?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_state(
    app: &AppHandle,
    id: &str,
    state: &str,
    error: Option<&str>,
) -> Result<(), String> {
    connection(app)?
        .execute(
            "UPDATE downloads SET state=?2, error=?3 WHERE id=?1",
            params![id, state, error],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
