# Заметки для ИИ-помощников

Astra — **личный вайбкод-форк** [Axiom](https://github.com/mylifeitsbest/axiom) для Windows, а не официальный upstream-проект.

## Границы

- Не открывайте issues, PR и не отправляйте изменения в `mylifeitsbest/axiom` без прямой просьбы владельца. Доска задач и правила upstream к этому репозиторию не относятся.
- Не пушьте и не публикуйте ничего без явной команды пользователя.
- Никогда не коммитьте профиль браузера (`E:\Astra` или `AXIOM_PROFILE`), `settings.json`, `vault.json`, `webview/`, куки, логи, `.env`, ключи API и личные данные. Для проверок используйте отдельный временный профиль через `AXIOM_PROFILE` и `AXIOM_NO_HANDOFF=1`.
- Не меняйте `LICENSE` и не удаляйте ссылки на оригинальных авторов из README.
- Видимый бренд — **Astra**. Внутренние `axiom://`, `window.axiom`, `AXIOM_*`, `axiom.localhost` и `axiom.ico` сохранены для совместимости.

## Проверки

```powershell
cargo +stable-x86_64-pc-windows-msvc build --release
cargo +stable-x86_64-pc-windows-msvc test --release -- --test-threads=1
```

- Проверенный таргет — Windows x64 (MSVC + WebView2). Linux-код унаследован, но в форке не тестируется.
- При изменении UI проверьте сценарий в запущенном `astra.exe` на временном профиле; юнит-тесты не заменяют проверку интерфейса.
- Перед коммитом: `git diff --check`, затем убедитесь, что в diff нет секретов, профилей, логов и личной почты.
- Для коммитов используйте GitHub noreply-адрес (`<id>+<username>@users.noreply.github.com`), а не личную почту.

## Документация

README.md и PRIVACY.md — на русском. Первый раздел README посвящён отличиям от Axiom; не обещайте «полностью офлайн» — перечисляйте реальные сетевые запросы честно. При добавлении сетевой функции обновите таблицу в PRIVACY.md и README.
