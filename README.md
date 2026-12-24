# service-desk
Мини-система учёта заявок

### Сборка
Для сборки проекта требуются:
[Node.js](https://nodejs.org/en/download), [Rust](https://rust-lang.org/learn/get-started/), [Webview2 Runtime](https://developer.microsoft.com/de-de/microsoft-edge/webview2?form=MA13LH&cs=2779666626#download)

`npm run tauri build`
output: src-tauri/target/release/***.exe

### Запуск
Запуск:
`npm ci`
`npm run tauri dev`
Готовые скомпилированные файлы находятся в Releases

### БД
База `desk.sqlite3` находится в `%LOCALAPPDATA%\ru.practice.servicedesk`

### Отправка уведомлений в телеграм
Для отправки уведомлений в бота в телеграмме может потребоваться VPN, из-за блокировок мессенджера
