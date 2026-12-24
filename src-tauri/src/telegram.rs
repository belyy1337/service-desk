use crate::store::*;
use rusqlite::{params, Connection};
use std::fs;
use tauri::State;

#[tauri::command]
pub fn save_bot(app: State<App>, token: String) -> Result<()> {
    let store = app.lock()?;
    let actor = store.admin()?;
    let token = token.trim();
    if token.is_empty() {
        if app.token_file.exists() {
            fs::remove_file(&app.token_file).map_err(|_| "Не удалось удалить токен")?;
        }
    } else {
        let valid = token.split_once(':').is_some_and(|(id, key)| {
            id.parse::<u64>().is_ok()
                && (20..=100).contains(&key.len())
                && key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        });
        if !valid {
            return Err("Проверьте токен бота".into());
        }
        let temp = app.token_file.with_extension("tmp");
        fs::write(&temp, token).map_err(|_| "Не удалось записать токен")?;
        fs::rename(temp, &app.token_file).map_err(|_| "Не удалось сохранить токен")?;
    }
    audit(&store.conn, Some(actor.id), "Изменены настройки Telegram")
}

pub fn recipients(db: &Connection, author: i64, assignee: Option<i64>) -> Result<Vec<String>> {
    list(
        db,
        "SELECT DISTINCT chat FROM users WHERE active=1 AND chat<>'' AND (id=? OR id=?)",
        params![author, assignee],
        |r| r.get(0),
    )
}

async fn send(app: &App, token: &str, chat: &str, text: &str) -> Result<()> {
    let response = app
        .http
        .post(format!("https://api.telegram.org/bot{token}/sendMessage"))
        .json(&serde_json::json!({ "chat_id": chat, "text": text }))
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "Telegram не ответил вовремя. Попробуйте ещё раз"
            } else {
                "Не удалось подключиться к api.telegram.org"
            }
        })?;
    if !response.status().is_success() {
        return Err(format!(
            "Telegram отклонил сообщение ({})",
            response.status().as_u16()
        ));
    }
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|_| "Некорректный ответ Telegram")?;
    if body["ok"] != true {
        return Err("Telegram не подтвердил отправку".into());
    }
    Ok(())
}

pub async fn notify(app: &App, actor: i64, chats: Vec<String>, text: String) -> Option<String> {
    let Ok(token) = fs::read_to_string(&app.token_file) else {
        return None;
    };
    let mut failed = 0;
    for chat in chats {
        if send(app, &token, &chat, &text).await.is_err() {
            failed += 1;
        }
    }
    if failed == 0 {
        return None;
    }
    let message = format!("Не доставлено уведомлений Telegram: {failed}");
    if let Ok(store) = app.lock() {
        let _ = audit(&store.conn, Some(actor), &format!("{text}. {message}"));
    }
    Some(message)
}

#[tauri::command]
pub async fn test_bot(app: State<'_, App>) -> Result<()> {
    let user = app.lock()?.user()?;
    if user.chat.is_empty() {
        return Err("Сначала сохраните Chat ID в профиле".into());
    }
    let token =
        fs::read_to_string(&app.token_file).map_err(|_| "Администратор ещё не настроил бота")?;
    send(
        &app,
        &token,
        &user.chat,
        "Проверка уведомлений Service Desk",
    )
    .await?;
    audit(
        &app.lock()?.conn,
        Some(user.id),
        "Отправлено тестовое уведомление",
    )
}
