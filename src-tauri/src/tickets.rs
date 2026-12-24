use crate::{store::*, telegram};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use tauri::State;

const SELECT: &str = "SELECT t.id,t.subject,t.description,t.category,c.name,t.priority,t.status,
    t.author,u.name,t.assignee,COALESCE(a.name,''),t.updated
    FROM tickets t JOIN categories c ON c.id=t.category JOIN users u ON u.id=t.author
    LEFT JOIN users a ON a.id=t.assignee";

#[derive(Serialize)]
pub struct Ticket {
    id: i64,
    subject: String,
    description: String,
    category: i64,
    category_name: String,
    priority: String,
    status: String,
    author: i64,
    author_name: String,
    assignee: Option<i64>,
    assignee_name: String,
    updated: String,
}

#[derive(Deserialize)]
pub struct TicketForm {
    subject: String,
    description: String,
    category: i64,
    priority: String,
}

#[derive(Serialize)]
pub struct Attachment {
    id: i64,
    name: String,
    size: i64,
}

#[derive(Serialize)]
pub struct Detail {
    ticket: Ticket,
    history: Vec<Event>,
    attachments: Vec<Attachment>,
    assignees: Vec<(i64, String)>,
    next: Vec<&'static str>,
    edit: bool,
    upload: bool,
    take: bool,
}

fn row(r: &Row) -> rusqlite::Result<Ticket> {
    Ok(Ticket {
        id: r.get(0)?,
        subject: r.get(1)?,
        description: r.get(2)?,
        category: r.get(3)?,
        category_name: r.get(4)?,
        priority: r.get(5)?,
        status: r.get(6)?,
        author: r.get(7)?,
        author_name: r.get(8)?,
        assignee: r.get(9)?,
        assignee_name: r.get(10)?,
        updated: r.get(11)?,
    })
}

pub fn status_name(status: &str) -> &str {
    match status {
        "new" => "Новая",
        "work" => "В работе",
        "review" => "На проверке",
        "closed" => "Закрыта",
        "rejected" => "Отклонена",
        _ => status,
    }
}

fn priority_name(priority: &str) -> &str {
    match priority {
        "low" => "Низкий",
        "normal" => "Обычный",
        _ => "Высокий",
    }
}

impl Ticket {
    fn open(&self) -> bool {
        matches!(self.status.as_str(), "new" | "work" | "review")
    }

    fn assignee_is(&self, user: &User) -> bool {
        self.assignee == Some(user.id) && user.role != "requester"
    }

    fn can_edit(&self, user: &User) -> bool {
        self.open()
            && (user.role == "admin"
                || self.status == "new" && self.author == user.id
                || self.status == "work" && self.assignee_is(user))
    }

    fn can_upload(&self, user: &User) -> bool {
        self.open() && (self.author == user.id || self.assignee_is(user) || user.role == "admin")
    }

    fn can_take(&self, user: &User) -> bool {
        self.status == "new" && self.assignee.is_none() && user.role == "agent"
    }

    fn next(&self, user: &User) -> Vec<&'static str> {
        let operator = self.assignee_is(user) || user.role == "admin";
        match self.status.as_str() {
            "new" if operator && self.assignee.is_some() => vec!["work"],
            "work" if operator => vec!["review"],
            "review" if user.role == "admin" || self.author == user.id => {
                vec!["closed", "rejected"]
            }
            _ => vec![],
        }
    }
}

fn get(db: &Connection, user: &User, id: i64) -> Result<Ticket> {
    let ticket = db
        .query_row(&format!("{SELECT} WHERE t.id=?"), [id], row)
        .optional()
        .map_err(db_error)?
        .ok_or("Заявка не найдена")?;
    if user.role == "admin"
        || ticket.author == user.id
        || ticket.assignee_is(user)
        || ticket.can_take(user)
    {
        Ok(ticket)
    } else {
        Err("Заявка недоступна".into())
    }
}

#[tauri::command]
pub fn tickets(app: State<App>) -> Result<Vec<Ticket>> {
    let store = app.lock()?;
    let user = store.user()?;
    list(
        &store.conn,
        &format!(
            "{SELECT} WHERE ?1='admin' OR t.author=?2
        OR (?1='agent' AND (t.assignee=?2 OR (t.status='new' AND t.assignee IS NULL)))
        ORDER BY t.updated DESC,t.id DESC"
        ),
        params![user.role, user.id],
        row,
    )
}

#[tauri::command]
pub fn detail(app: State<App>, id: i64) -> Result<Detail> {
    let store = app.lock()?;
    let user = store.user()?;
    let ticket = get(&store.conn, &user, id)?;
    let history = list(
        &store.conn,
        "SELECT h.event,u.name,h.time FROM history h
        JOIN users u ON u.id=h.actor WHERE h.ticket=? ORDER BY h.id DESC",
        [id],
        event_row,
    )?;
    let attachments = list(
        &store.conn,
        "SELECT id,name,length(content) FROM attachments WHERE ticket=?",
        [id],
        |r| {
            Ok(Attachment {
                id: r.get(0)?,
                name: r.get(1)?,
                size: r.get(2)?,
            })
        },
    )?;
    let assignees = if user.role == "admin" && ticket.open() {
        list(
            &store.conn,
            "SELECT id,name FROM users WHERE active=1 AND role IN ('agent','admin')
            ORDER BY name,id",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
    } else {
        vec![]
    };
    Ok(Detail {
        edit: ticket.can_edit(&user),
        upload: ticket.can_upload(&user),
        take: ticket.can_take(&user),
        next: ticket.next(&user),
        ticket,
        history,
        attachments,
        assignees,
    })
}

#[tauri::command]
pub fn save_ticket(app: State<App>, id: Option<i64>, form: TicketForm) -> Result<i64> {
    let subject = required(&form.subject, 120, "Тема")?;
    let description = required(&form.description, 4000, "Описание")?;
    if !matches!(form.priority.as_str(), "low" | "normal" | "high") {
        return Err("Недопустимый приоритет".into());
    }
    let mut store = app.lock()?;
    let user = store.user()?;
    let tx = store.write()?;
    let previous = id.map(|id| get(&tx, &user, id)).transpose()?;
    let category: Option<(String, bool)> = tx
        .query_row(
            "SELECT name,active FROM categories WHERE id=?",
            [form.category],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    let (category_name, active) = category.ok_or("Категория не найдена")?;
    if !active
        && previous
            .as_ref()
            .is_none_or(|t| t.category != form.category)
    {
        return Err("Выберите действующую категорию".into());
    }
    let id = if let Some(ticket) = previous {
        if !ticket.can_edit(&user) {
            return Err("Редактирование недоступно".into());
        }
        let mut changes = vec![];
        if ticket.subject != subject {
            changes.push(format!("Тема: «{}» → «{subject}»", ticket.subject));
        }
        if ticket.description != description {
            changes.push("Описание изменено".into());
        }
        if ticket.category != form.category {
            changes.push(format!(
                "Категория: {} → {category_name}",
                ticket.category_name
            ));
        }
        if ticket.priority != form.priority {
            changes.push(format!(
                "Приоритет: {} → {}",
                priority_name(&ticket.priority),
                priority_name(&form.priority)
            ));
        }
        if !changes.is_empty() {
            tx.execute("UPDATE tickets SET subject=?,description=?,category=?,priority=?,updated=CURRENT_TIMESTAMP WHERE id=?",
                params![subject, description, form.category, form.priority, ticket.id]).map_err(db_error)?;
            history(&tx, ticket.id, user.id, &changes.join("; "))?;
        }
        ticket.id
    } else {
        tx.execute(
            "INSERT INTO tickets(subject,description,category,priority,author) VALUES (?,?,?,?,?)",
            params![subject, description, form.category, form.priority, user.id],
        )
        .map_err(db_error)?;
        let id = tx.last_insert_rowid();
        history(&tx, id, user.id, "Создана заявка")?;
        id
    };
    tx.commit().map_err(db_error)?;
    Ok(id)
}

#[tauri::command]
pub async fn assign(app: State<'_, App>, id: i64, assignee: Option<i64>) -> Result<Option<String>> {
    let (actor, chats, message) = {
        let mut store = app.lock()?;
        let user = store.user()?;
        let tx = store.write()?;
        let ticket = get(&tx, &user, id)?;
        let taking = ticket.can_take(&user) && assignee == Some(user.id);
        if !taking && (user.role != "admin" || !ticket.open()) {
            return Err("Назначение недоступно".into());
        }
        if assignee.is_none() && ticket.status != "new" {
            return Err("У заявки в работе или на проверке должен быть исполнитель".into());
        }
        if assignee == ticket.assignee {
            return Ok(None);
        }
        let name: String = if let Some(assignee) = assignee {
            tx.query_row(
                "SELECT name FROM users WHERE id=? AND active=1 AND role IN ('agent','admin')",
                [assignee],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_error)?
            .ok_or("Исполнитель недоступен")?
        } else {
            "Не назначен".into()
        };
        let old = if ticket.assignee.is_some() {
            &ticket.assignee_name
        } else {
            "Не назначен"
        };
        tx.execute(
            "UPDATE tickets SET assignee=?,status=?,updated=CURRENT_TIMESTAMP WHERE id=?",
            params![assignee, if taking { "work" } else { &ticket.status }, id],
        )
        .map_err(db_error)?;
        history(&tx, id, user.id, &format!("Исполнитель: {old} → {name}"))?;
        if taking {
            history(&tx, id, user.id, "Статус: Новая → В работе")?;
        }
        let mut chats = telegram::recipients(&tx, ticket.author, assignee)?;
        for chat in telegram::recipients(&tx, ticket.author, ticket.assignee)? {
            if !chats.contains(&chat) {
                chats.push(chat);
            }
        }
        tx.commit().map_err(db_error)?;
        let message = if taking {
            format!("Заявка №{id}. Назначен исполнитель, статус «В работе».")
        } else {
            format!("Заявка №{id}. Исполнитель изменён.")
        };
        (user.id, chats, message)
    };
    Ok(telegram::notify(&app, actor, chats, message).await)
}

#[tauri::command]
pub async fn change_status(app: State<'_, App>, id: i64, status: String) -> Result<Option<String>> {
    let (actor, chats) = {
        let mut store = app.lock()?;
        let user = store.user()?;
        let tx = store.write()?;
        let ticket = get(&tx, &user, id)?;
        if !ticket.next(&user).contains(&status.as_str()) {
            return Err("Этот переход недоступен".into());
        }
        tx.execute(
            "UPDATE tickets SET status=?,updated=CURRENT_TIMESTAMP WHERE id=?",
            params![status, id],
        )
        .map_err(db_error)?;
        history(
            &tx,
            id,
            user.id,
            &format!(
                "Статус: {} → {}",
                status_name(&ticket.status),
                status_name(&status)
            ),
        )?;
        let chats = telegram::recipients(&tx, ticket.author, ticket.assignee)?;
        tx.commit().map_err(db_error)?;
        (user.id, chats)
    };
    Ok(telegram::notify(
        &app,
        actor,
        chats,
        format!("Заявка №{id}. Статус «{}».", status_name(&status)),
    )
    .await)
}

const MAX_FILE: u64 = 10 * 1024 * 1024;

fn valid_file(name: &str, data: &[u8]) -> bool {
    if data.is_empty() || data.len() as u64 > MAX_FILE {
        return false;
    }
    match name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => data.starts_with(b"\x89PNG\r\n\x1a\n"),
        Some("jpg" | "jpeg") => data.starts_with(&[0xff, 0xd8, 0xff]),
        Some("pdf") => data.starts_with(b"%PDF-"),
        Some("txt") => std::str::from_utf8(data).is_ok_and(|s| {
            s.chars()
                .all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))
        }),
        _ => false,
    }
}

#[tauri::command]
pub async fn upload(app: State<'_, App>, handle: tauri::AppHandle, id: i64) -> Result<()> {
    use std::{fs::File, io::Read};
    use tauri_plugin_dialog::DialogExt;

    let start_user = {
        let store = app.lock()?;
        let user = store.user()?;
        if !get(&store.conn, &user, id)?.can_upload(&user) {
            return Err("Добавление вложений недоступно".into());
        }
        user.id
    };
    let Some(file) = handle
        .dialog()
        .file()
        .set_title("Вложение к заявке")
        .add_filter("Вложения", &["png", "jpg", "jpeg", "pdf", "txt"])
        .blocking_pick_file()
    else {
        return Ok(());
    };
    let path = file.into_path().map_err(|_| "Путь к файлу недоступен")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Недопустимое имя файла")?;
    let mut data = vec![];
    File::open(&path)
        .map_err(|_| "Не удалось открыть файл")?
        .take(MAX_FILE + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Не удалось прочитать файл")?;
    if !valid_file(name, &data) {
        return Err("Допустимы PNG, JPEG, PDF и TXT в UTF-8 размером до 10 МБ".into());
    }
    let mut store = app.lock()?;
    let user = store.user()?;
    let tx = store.write()?;
    if user.id != start_user || !get(&tx, &user, id)?.can_upload(&user) {
        return Err("Добавление вложений недоступно".into());
    }
    tx.execute(
        "INSERT INTO attachments(ticket,name,content) VALUES (?,?,?)",
        params![id, name, data],
    )
    .map_err(db_error)?;
    tx.execute(
        "UPDATE tickets SET updated=CURRENT_TIMESTAMP WHERE id=?",
        [id],
    )
    .map_err(db_error)?;
    history(&tx, id, user.id, &format!("Добавлен файл «{name}»"))?;
    tx.commit().map_err(db_error)
}

#[tauri::command]
pub async fn download(app: State<'_, App>, handle: tauri::AppHandle, file_id: i64) -> Result<()> {
    use tauri_plugin_dialog::DialogExt;

    let (id, name, start_user) = {
        let store = app.lock()?;
        let user = store.user()?;
        let (id, name): (i64, String) = store
            .conn
            .query_row(
                "SELECT ticket,name FROM attachments WHERE id=?",
                [file_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?
            .ok_or("Файл не найден")?;
        get(&store.conn, &user, id)?;
        (id, name, user.id)
    };
    let Some(path) = handle
        .dialog()
        .file()
        .set_title("Сохранить вложение")
        .set_file_name(&name)
        .blocking_save_file()
    else {
        return Ok(());
    };
    let path = path.into_path().map_err(|_| "Папка недоступна")?;
    let store = app.lock()?;
    let user = store.user()?;
    if user.id != start_user {
        return Err("Сеанс изменился".into());
    }
    get(&store.conn, &user, id)?;
    let data: Vec<u8> = store
        .conn
        .query_row(
            "SELECT content FROM attachments WHERE id=?",
            [file_id],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    std::fs::write(path, data).map_err(|_| "Не удалось сохранить файл")?;
    audit(
        &store.conn,
        Some(user.id),
        &format!("Скачан файл «{name}» из заявки №{id}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_changes_depend_on_role_and_stage() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        db.execute_batch(
            "INSERT INTO users(id,name,login,password,role) VALUES
                (1,'Автор','author','test','requester'), (2,'Исполнитель','agent','test','agent');
             INSERT INTO tickets(id,subject,description,category,priority,author,assignee)
                VALUES (1,'Тема','Описание',1,'normal',1,2);",
        )
        .unwrap();
        let mut store = Store {
            conn: db,
            session: Some(1),
        };
        let author = store.user().unwrap();
        store.session = Some(2);
        let agent = store.user().unwrap();
        let mut ticket = get(&store.conn, &author, 1).unwrap();

        assert!(ticket.next(&author).is_empty());
        assert_eq!(ticket.next(&agent), ["work"]);
        ticket.status = "work".into();
        assert_eq!(ticket.next(&agent), ["review"]);
        assert!(ticket.next(&author).is_empty());
        ticket.status = "review".into();
        assert_eq!(ticket.next(&author), ["closed", "rejected"]);
        assert!(ticket.next(&agent).is_empty());
        ticket.status = "closed".into();
        assert!(ticket.next(&author).is_empty());
        ticket.status = "rejected".into();
        assert!(ticket.next(&author).is_empty());
    }

    #[test]
    fn file_type_and_size_must_match() {
        assert!(valid_file("file.PDF", b"%PDF-1.7"));
        assert!(valid_file("file.txt", "Текст".as_bytes()));
        assert!(!valid_file("file.png", b"%PDF-1.7"));
        assert!(!valid_file("file.exe", b"test"));
        assert!(!valid_file("file.txt", &[]));
        assert!(!valid_file("file.txt", &vec![b'a'; MAX_FILE as usize + 1]));
    }
}
