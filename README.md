# service-desk
Мини-система учёта заявок

### Сборка
Для сборки проекта требуются:
Node.js, Rust, Webview2 Runtime

npm run tauri build
output: src-tauri/target/release/***.exe

### Запуск
Запуск:
npm ci
npm run tauri dev
Готовые скомпилированные файлы находятся в Releases

### БД
База desk.sqlite3 находится в %LOCALAPPDATA%\ru.practice.servicedesk
