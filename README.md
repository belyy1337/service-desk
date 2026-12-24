# service-desk
Мини-система учёта заявок

Для сборки проекта требуются:
Node.js, Rust, Webview2 Runtime

npm run tauri build
output: src-tauri/target/release/***.exe

Запуск:
npm ci
npm run tauri dev
Готовые скомпилированные файлы находятся в Releases

База desk.sqlite3 находится в %LOCALAPPDATA%\ru.practice.servicedesk
