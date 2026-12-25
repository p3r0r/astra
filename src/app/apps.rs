//! Установка вкладки как приложения и окна приложений (`astra://app/<id>`).
//!
//! Окно приложения — обычное окно `Win` с одной вкладкой, но интерфейс скрывает
//! вкладки, адресную строку и панели, оставляя заголовок с названием и кнопками окна.
//! Ярлык запускает `astra.exe astra://app/<id>`; уже открытая Astra получает токен
//! через instance-сокет и открывает (или поднимает) нужное окно.

use super::*;
use crate::storage::apps;

/// Префикс аргумента запуска и ярлыка установленного приложения.
pub(super) const APP_ARG_PREFIX: &str = "astra://app/";

/// Устаревший ярлык не должен запускать пустое окно вместо сохранённой сессии.
pub(super) fn has_installed_app_arg(paths: &Paths, args: &[String]) -> bool {
    let installed = apps::load(paths);
    args.iter()
        .filter_map(|arg| arg.strip_prefix(APP_ARG_PREFIX))
        .any(|id| installed.iter().any(|app| app.id == id.trim_end_matches('/')))
}

impl App {
    /// Пункт «Установить как приложение…» в меню вкладки.
    pub(super) fn install_app(&mut self, id: TabId) {
        if self.win().private {
            self.send(&ToUi::Toast {
                text: "В окне инкогнито приложения не устанавливаются",
            });
            return;
        }
        let Some((url, title)) = self
            .tabs
            .get(id)
            .map(|t| (t.url.clone(), t.title.clone()))
        else {
            return;
        };
        let app = match apps::install(&self.paths, &url, &title) {
            Ok(app) => app,
            Err(err) => {
                self.send(&ToUi::Toast { text: &err.to_string() });
                return;
            }
        };
        #[cfg(windows)]
        match crate::system::app_shortcuts(&app) {
            Ok(()) => self.send(&ToUi::Toast {
                text: &format!("Приложение установлено: {}", app.name),
            }),
            Err(err) => {
                eprintln!("ярлык приложения «{}» не создан: {err:#}", app.name);
                self.send(&ToUi::Toast {
                    text: "Приложение открыто, но ярлык создать не удалось",
                });
            }
        }
        #[cfg(not(windows))]
        {
            let _ = &app;
            self.send(&ToUi::Toast {
                text: "Приложение открыто в отдельном окне",
            });
        }
        self.open_installed_app(&app.id);
    }

    /// Открыть окно установленного приложения по ID из токена `astra://app/<id>`.
    pub(super) fn open_installed_app(&mut self, raw_id: &str) {
        let id = raw_id.trim_end_matches('/');
        if !apps::is_valid_id(id) {
            self.send(&ToUi::Toast {
                text: "Приложение не найдено",
            });
            return;
        }
        let Some(app) = apps::load(&self.paths)
            .into_iter()
            .find(|a| a.id == id)
        else {
            self.send(&ToUi::Toast {
                text: "Приложение не найдено — установите его заново из вкладки",
            });
            return;
        };
        // Второй ярлык того же приложения поднимает уже открытое окно.
        if let Some(win) = self
            .wins
            .iter()
            .find(|w| w.app.as_ref().is_some_and(|a| a.id == app.id))
            .map(|w| w.id)
        {
            self.enter(win);
            self.raise_window();
            return;
        }
        self.pending_windows.push(windows::NewWindow {
            tabs: Vec::new(),
            at: None,
            private: false,
            then: None,
            app: Some(app),
        });
    }

    /// Страница из окна приложения просит новую вкладку или окно: открываем её
    /// в обычном окне браузера, а не в скрытой полосе приложения.
    pub(super) fn open_in_browser_window(&mut self, urls: Vec<String>) {
        if urls.is_empty() {
            return;
        }
        let private = self.win().private;
        if let Some(target) = self
            .wins
            .iter()
            .find(|w| w.app.is_none() && w.private == private)
            .map(|w| w.id)
        {
            self.enter(target);
            self.raise_window();
            self.open_external(&urls);
        } else {
            self.pending_windows.push(windows::NewWindow {
                tabs: Vec::new(),
                at: None,
                private,
                then: Some(windows::Then::External(urls)),
                app: None,
            });
        }
    }
}

impl Win {
    pub(super) fn is_app(&self) -> bool {
        self.app.is_some()
    }
}
