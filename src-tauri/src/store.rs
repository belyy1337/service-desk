use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use std::{path::PathBuf, sync::Mutex, time::Duration};

pub type Result<T> = std::result::Result<T, String>;

pub struct App {
    pub db: Mutex<Store>,
    pub token_file: PathBuf,
    pub http: reqwest::Client,
}

pub struct Store {
    pub conn: Connection,
    pub session: Option<i64>,
}

#[derive(Serialize, Clone)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub login: String,
    pub role: String,
    pub active: bool,
    pub chat: String,
}

#[derive(Serialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub active: bool,
}

#[derive(Serialize)]
pub struct Event {
    pub event: String,
    pub actor: String,
    pub time: String,
}

pub fn db_error(_: rusqlite::Error) -> String {
    "Ошибка базы данных".into()
}

pub fn required(value: &str, max: usize, label: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(format!("{label}: нужна строка от 1 до {max} символов"));
    }
    Ok(value.into())
}

pub fn user_row(row: &Row) -> rusqlite::Result<User> {
    Ok(User {
        id: row.get(0)?,
        name: row.get(1)?,
        login: row.get(2)?,
        role: row.get(3)?,
        active: row.get(4)?,
        chat: row.get(5)?,
    })
}

pub fn event_row(row: &Row) -> rusqlite::Result<Event> {
    Ok(Event {
        event: row.get(0)?,
        actor: row.get(1)?,
        time: row.get(2)?,
    })
}

pub fn list<T>(
    db: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
    map: fn(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = db.prepare(sql).map_err(db_error)?;
    let rows = statement.query_map(args, map).map_err(db_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_error)
}

pub fn audit(db: &Connection, actor: Option<i64>, event: &str) -> Result<()> {
    db.execute(
        "INSERT INTO audit(actor,event) VALUES (?,?)",
        params![actor, event],
    )
    .map_err(db_error)?;
    Ok(())
}

pub fn history(db: &Connection, ticket: i64, actor: i64, event: &str) -> Result<()> {
    db.execute(
        "INSERT INTO history(ticket,actor,event) VALUES (?,?,?)",
        params![ticket, actor, event],
    )
    .map_err(db_error)?;
    audit(db, Some(actor), &format!("Заявка №{ticket}: {event}"))
}

pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(3))?;
    conn.execute_batch(include_str!("schema.sql"))
}

impl App {
    pub fn lock(&self) -> Result<std::sync::MutexGuard<'_, Store>> {
        self.db.lock().map_err(|_| "База данных недоступна".into())
    }
}

impl Store {
    pub fn empty(&self) -> Result<bool> {
        self.conn
            .query_row("SELECT NOT EXISTS(SELECT 1 FROM users)", [], |r| r.get(0))
            .map_err(db_error)
    }

    pub fn user(&self) -> Result<User> {
        self.conn
            .query_row(
                "SELECT id,name,login,role,active,chat FROM users WHERE id=? AND active=1",
                [self.session],
                user_row,
            )
            .optional()
            .map_err(db_error)?
            .ok_or_else(|| "Войдите в систему".into())
    }

    pub fn admin(&self) -> Result<User> {
        let user = self.user()?;
        if user.role != "admin" {
            return Err("Доступ только для администратора".into());
        }
        Ok(user)
    }

    pub fn write(&mut self) -> Result<rusqlite::Transaction<'_>> {
        self.conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)
    }
}
