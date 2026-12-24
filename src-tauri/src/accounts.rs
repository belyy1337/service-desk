use crate::store::*;
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand_core::OsRng;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use tauri::State;

#[tauri::command]
pub fn needs_setup(app: State<App>) -> Result<bool> {
    app.lock()?.empty()
}

#[tauri::command]
pub async fn register(
    app: State<'_, App>,
    name: String,
    login: String,
    password: String,
    demo: bool,
) -> Result<User> {
    let name = required(&name, 80, "Имя")?;
    let login = login.trim().to_ascii_lowercase();
    if !(3..=32).contains(&login.len())
        || !login
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err("Логин: 3–32 латинских буквы, цифры, дефис или подчёркивание".into());
    }
    if !(8..=128).contains(&password.chars().count()) {
        return Err("Пароль должен содержать от 8 до 128 символов".into());
    }
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map_err(|_| "Не удалось создать пароль")?
        .to_string();
    let mut store = app.lock()?;
    let tx = store.write()?;
    let taken: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE login=?)",
            [&login],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if taken {
        return Err("Этот логин уже занят".into());
    }
    let first: bool = tx
        .query_row("SELECT NOT EXISTS(SELECT 1 FROM users)", [], |r| r.get(0))
        .map_err(db_error)?;
    let role = if first { "admin" } else { "requester" };
    tx.execute(
        "INSERT INTO users(name,login,password,role) VALUES (?,?,?,?)",
        params![name, login, hash, role],
    )
    .map_err(db_error)?;
    let id = tx.last_insert_rowid();
    audit(&tx, Some(id), "Регистрация")?;
    if first && demo {
        for (subject, description, category, priority) in [
            (
                "Не печатает принтер в кабинете 204",
                "Задание остаётся в очереди печати.",
                1,
                "high",
            ),
            (
                "Установить программу для просмотра PDF",
                "Нужна программа на учебном компьютере.",
                2,
                "normal",
            ),
            (
                "Открыть доступ к общей папке",
                "Нужен доступ к папке с инструкциями.",
                3,
                "low",
            ),
        ] {
            tx.execute("INSERT INTO tickets(subject,description,category,priority,author) VALUES (?,?,?,?,?)",
                params![subject, description, category, priority, id]).map_err(db_error)?;
            history(&tx, tx.last_insert_rowid(), id, "Создана учебная заявка")?;
        }
    }
    tx.commit().map_err(db_error)?;
    store.session = Some(id);
    store.user()
}

#[tauri::command]
pub async fn login(app: State<'_, App>, login: String, password: String) -> Result<User> {
    let mut store = app.lock()?;
    let account: Option<(i64, String, bool)> = store
        .conn
        .query_row(
            "SELECT id,password,active FROM users WHERE login=?",
            [login.trim().to_ascii_lowercase()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(db_error)?;
    if let Some((id, hash, active)) = account {
        if active
            && password.len() <= 512
            && PasswordHash::new(&hash).is_ok_and(|hash| {
                Argon2::default()
                    .verify_password(password.as_bytes(), &hash)
                    .is_ok()
            })
        {
            audit(&store.conn, Some(id), "Вход")?;
            store.session = Some(id);
            return store.user();
        }
    }
    audit(&store.conn, None, "Неудачная попытка входа")?;
    Err("Неверный логин или пароль либо учётная запись отключена".into())
}

#[tauri::command]
pub fn logout(app: State<App>) -> Result<()> {
    let mut store = app.lock()?;
    if let Some(id) = store.session.take() {
        audit(&store.conn, Some(id), "Выход")?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_chat(app: State<App>, chat: String) -> Result<User> {
    let chat = chat.trim();
    if !chat.is_empty() && chat.parse::<i64>().ok().filter(|n| *n > 0).is_none() {
        return Err("Укажите числовой Chat ID личного чата".into());
    }
    let mut store = app.lock()?;
    let actor = store.user()?;
    let tx = store.write()?;
    tx.execute(
        "UPDATE users SET chat=? WHERE id=?",
        params![chat, actor.id],
    )
    .map_err(db_error)?;
    audit(&tx, Some(actor.id), "Изменён Telegram Chat ID")?;
    tx.commit().map_err(db_error)?;
    store.user()
}

#[tauri::command]
pub fn categories(app: State<App>) -> Result<Vec<Category>> {
    let store = app.lock()?;
    store.user()?;
    list(
        &store.conn,
        "SELECT id,name,active FROM categories ORDER BY name",
        [],
        |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                active: r.get(2)?,
            })
        },
    )
}

#[derive(Serialize)]
pub struct AdminData {
    users: Vec<User>,
    audit: Vec<Event>,
    telegram: bool,
}

#[tauri::command]
pub fn admin_data(app: State<App>) -> Result<AdminData> {
    let store = app.lock()?;
    store.admin()?;
    Ok(AdminData {
        users: list(
            &store.conn,
            "SELECT id,name,login,role,active,'' FROM users ORDER BY id",
            [],
            user_row,
        )?,
        audit: list(
            &store.conn,
            "SELECT audit.event,COALESCE(users.name,'Система'),audit.time
            FROM audit LEFT JOIN users ON users.id=audit.actor ORDER BY audit.id DESC LIMIT 300",
            [],
            event_row,
        )?,
        telegram: app.token_file.is_file(),
    })
}

#[tauri::command]
pub fn save_user(app: State<App>, id: i64, role: String, active: bool) -> Result<()> {
    let mut store = app.lock()?;
    let actor = store.admin()?;
    if actor.id == id {
        return Err("Нельзя менять собственную роль или отключать свой аккаунт".into());
    }
    if !matches!(role.as_str(), "requester" | "agent" | "admin") {
        return Err("Недопустимая роль".into());
    }
    let tx = store.write()?;
    if !active || role == "requester" {
        let working: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tickets WHERE assignee=? AND status IN ('new','work','review'))",
            [id], |r| r.get(0)).map_err(db_error)?;
        if working {
            return Err("Сначала переназначьте открытые заявки пользователя".into());
        }
    }
    if tx
        .execute(
            "UPDATE users SET role=?,active=? WHERE id=?",
            params![role, active, id],
        )
        .map_err(db_error)?
        == 0
    {
        return Err("Пользователь не найден".into());
    }
    audit(
        &tx,
        Some(actor.id),
        &format!(
            "Изменён пользователь №{id}: роль {}, {}",
            match role.as_str() {
                "admin" => "администратор",
                "agent" => "исполнитель",
                _ => "заявитель",
            },
            if active {
                "активен"
            } else {
                "отключён"
            }
        ),
    )?;
    tx.commit().map_err(db_error)
}

#[tauri::command]
pub fn save_category(app: State<App>, id: Option<i64>, name: String, active: bool) -> Result<()> {
    let name = required(&name, 60, "Название")?;
    let mut store = app.lock()?;
    let actor = store.admin()?;
    let tx = store.write()?;
    let names = list(&tx, "SELECT id,name FROM categories", [], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    if names
        .iter()
        .any(|(key, existing)| Some(*key) != id && existing.to_lowercase() == name.to_lowercase())
    {
        return Err("Категория с таким названием уже есть".into());
    }
    if let Some(id) = id {
        if tx
            .execute(
                "UPDATE categories SET name=?,active=? WHERE id=?",
                params![name, active, id],
            )
            .map_err(db_error)?
            == 0
        {
            return Err("Категория не найдена".into());
        }
    } else {
        tx.execute(
            "INSERT INTO categories(name,active) VALUES (?,?)",
            params![name, active],
        )
        .map_err(db_error)?;
    }
    audit(
        &tx,
        Some(actor.id),
        &format!(
            "Сохранена категория «{name}», {}",
            if active {
                "активна"
            } else {
                "в архиве"
            }
        ),
    )?;
    tx.commit().map_err(db_error)
}
