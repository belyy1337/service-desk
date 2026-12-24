#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod store;
mod telegram;
mod tickets;

use rusqlite::Connection;
use std::{fs, sync::Mutex, time::Duration};
use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let folder = app.path().app_local_data_dir()?;
            fs::create_dir_all(&folder)?;
            let conn = Connection::open(folder.join("desk.sqlite3"))?;
            store::init(&conn)?;
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(15))
                .build()?;
            app.manage(store::App {
                db: Mutex::new(store::Store {
                    conn,
                    session: None,
                }),
                token_file: folder.join("telegram.token"),
                http,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts::needs_setup,
            accounts::register,
            accounts::login,
            accounts::logout,
            accounts::set_chat,
            accounts::categories,
            accounts::admin_data,
            accounts::save_user,
            accounts::save_category,
            telegram::save_bot,
            telegram::test_bot,
            tickets::tickets,
            tickets::detail,
            tickets::save_ticket,
            tickets::assign,
            tickets::change_status,
            tickets::upload,
            tickets::download
        ])
        .run(tauri::generate_context!())
        .expect("Не удалось запустить Service Desk");
}
