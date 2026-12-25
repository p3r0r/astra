//! Настройки браузера. Внешний вид хранится как непрозрачный JSON:
//! его схему знает только интерфейс, Rust лишь ограничивает размер.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    ipc::SettingsIn,
    storage,
    tabs::{
        identity::{self, Agent, Referer},
        omnibox::{self, Engine, Search},
        sleep,
    },
};

pub const FILE: &str = "settings.json";
const MAX_SLEEP_MINUTES: u32 = 24 * 60;
/// Ползунок «Фоновых вкладок в памяти»: 1–30 и «без ограничения» (0).
const MAX_LIVE_TABS: u32 = 30;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeColors {
    pub window: String,
    pub page: String,
    /// Что сайты видят в `prefers-color-scheme`: dark, light или auto (как в системе).
    pub scheme: String,
}

impl Default for ThemeColors {
    fn default() -> Self {
        Self {
            window: "#141418".into(),
            page: "#19191e".into(),
            scheme: "dark".into(),
        }
    }
}

impl ThemeColors {
    pub fn theme(&self) -> wry::Theme {
        match self.scheme.as_str() {
            "light" => wry::Theme::Light,
            "auto" => wry::Theme::Auto,
            _ => wry::Theme::Dark,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Тема, раскладка, шрифты, свой CSS — всё, что настраивает интерфейс.
    pub appearance: Map<String, Value>,
    /// Поисковая система адресной строки.
    #[serde(deserialize_with = "omnibox::lenient_engine")]
    pub search_engine: Engine,
    /// Свой адрес поиска с `%s` на месте запроса (для `custom`). Хранится,
    /// даже когда выбрана другая система, чтобы к нему можно было вернуться.
    pub search_custom: String,
    /// Запрос из адресной строки уходит и в поисковую систему, и в AI Mode.
    pub double_search: bool,
    /// Подсказки поисковой системы в адресной строке: набранное уходит в неё
    /// ещё до Enter (см. `suggest`, PRIVACY.md).
    pub search_suggest: bool,
    /// Помощник спрашивает свою модель ИИ (см. `agent`).
    pub helper_ai: bool,
    /// База OpenAI-совместимого API для помощника: `https://api.openai.com/v1`
    /// или свой сервер. Пусто — помощник не спрашивает ИИ.
    pub ai_api_base: String,
    /// Ключ API (шлётся как `Authorization: Bearer …`).
    pub ai_api_key: String,
    /// Имя модели, например `gpt-4o-mini`.
    pub ai_model: String,
    /// Закрытая панель ИИ при следующем открытии начинает новый разговор,
    /// а не показывает прежний (см. `App::ai_step`).
    pub ai_new_chat: bool,
    /// Самые посещаемые сайты из истории на плитках новой вкладки, после закреплённых.
    /// Выключены — на новой вкладке только закреплённые сайты и «+» (см. `App::newtab_tiles`).
    pub newtab_frequent: bool,
    /// Шапка Google в панели ИИ (значки, «Войти», вкладки «Режим ИИ / Все / Картинки…»).
    /// По умолчанию спрятана: ответу — всё место панели (см. `ai_panel::header`).
    pub ai_google_header: bool,
    /// Новая пустая вкладка закрывает прежние пустые вкладки окна (см. `App::new_tab`):
    /// сколько ни жми Ctrl+T, пустая вкладка одна.
    pub newtab_single: bool,
    /// Открывать вкладки прошлого запуска. Выключено — Astra, запущенный человеком,
    /// начинает с новой вкладки (закреплённые остаются). Перезапуск самим Astra
    /// и запуск после вылета вкладки возвращают всегда.
    pub restore_tabs: bool,
    /// Окно при запуске — развёрнутым на весь экран, как бы его ни закрыли.
    /// Самый первый запуск (сессии ещё нет) открывает развёрнутое окно и без этого.
    pub start_maximized: bool,
    /// Своя папка для загрузок; пусто — системная «Загрузки» (см. `downloads::folder`).
    /// Папки нет (флешку вынули) — файлы снова идут в системную.
    pub download_dir: String,
    /// Через сколько минут неактивности усыплять вкладку (0 — никогда).
    pub sleep_minutes: u32,
    /// Сколько фоновых вкладок держать загруженными (0 — без ограничения).
    /// Лишние, самые давние, засыпают сразу.
    pub live_tabs: u32,
    /// Сайты, вкладки которых не засыпают, как с «не усыплять»: `youtube.com` —
    /// это и `www.youtube.com`, и `m.youtube.com` (см. `tabs::sleep::site`).
    #[serde(deserialize_with = "sleep::lenient_sites")]
    pub no_sleep_sites: Vec<String>,
    /// Цвета темы, чтобы новые webview не мигали белым.
    pub colors: ThemeColors,
    /// Пройдено ли приветствие первого запуска.
    pub onboarded: bool,
    /// Принудительно затемнять сайты без своей тёмной темы (WebView2, после перезапуска).
    pub force_dark: bool,
    /// Linux: обходы WebKitGTK для NVIDIA (мигание, окно закрывается само).
    /// Применяются при запуске, см. `system::gpu`.
    pub gpu: crate::system::gpu::Gpu,
    /// Linux: интерфейс (панель, вкладки, островок) рисует процессор, а не видеокарта.
    /// Без своего GL-контекста и буферов композитора процесс интерфейса занимает
    /// заметно меньше памяти; анимации считает процессор. Применяется при запуске.
    pub ui_cpu: bool,
    /// Перевод страниц: язык, автоперевод, предлагать ли перевод.
    pub translate: crate::translate::Prefs,
    /// Убирать метки слежки (`utm_*`, `fbclid`, `gclid`…) из открываемых адресов.
    pub strip_tracking: bool,
    /// Блокировать рекламу во вкладках (см. `adblock`).
    pub adblock: bool,
    /// Раз в несколько дней скачивать свежие списки фильтров рекламы (PRIVACY.md).
    pub adblock_updates: bool,
    /// Сайты, где реклама не блокируется: `example.com` — и его поддомены.
    #[serde(deserialize_with = "sleep::lenient_sites")]
    pub adblock_sites: Vec<String>,
    /// Каким браузером вкладки представляются сайтам.
    #[serde(deserialize_with = "identity::lenient")]
    pub user_agent: Agent,
    /// Своя строка User-Agent (для `custom`). Хранится и при другом выборе.
    pub user_agent_custom: String,
    /// Что вкладки шлют в заголовке Referer.
    #[serde(deserialize_with = "identity::lenient")]
    pub referer: Referer,
    /// Свой адрес для Referer (для `custom`).
    pub referer_custom: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Map::new(),
            search_engine: Engine::DuckDuckGo,
            search_custom: String::new(),
            double_search: true,
            search_suggest: true,
            helper_ai: true,
            ai_api_base: String::new(),
            ai_api_key: String::new(),
            ai_model: String::new(),
            ai_new_chat: true,
            ai_google_header: false,
            newtab_frequent: true,
            newtab_single: true,
            restore_tabs: true,
            start_maximized: false,
            download_dir: String::new(),
            sleep_minutes: 5,
            live_tabs: 3,
            no_sleep_sites: Vec::new(),
            colors: ThemeColors::default(),
            onboarded: false,
            force_dark: false,
            gpu: crate::system::gpu::Gpu::Auto,
            ui_cpu: false,
            translate: crate::translate::Prefs::default(),
            strip_tracking: true,
            adblock: true,
            adblock_updates: true,
            adblock_sites: Vec::new(),
            user_agent: Agent::Default,
            user_agent_custom: String::new(),
            referer: Referer::Default,
            referer_custom: String::new(),
        }
    }
}

impl Settings {
    pub fn load(paths: &storage::Paths) -> Self {
        storage::read_json::<Settings>(&paths.root.join(FILE))
            .map(Settings::sanitized)
            .unwrap_or_default()
    }

    pub fn save(&self, paths: &storage::Paths) -> anyhow::Result<()> {
        storage::write_json(&paths.root.join(FILE), self)
    }

    /// Применяет присланные интерфейсом значения. Адрес API проверяется отдельно.
    pub fn apply(&mut self, incoming: SettingsIn) {
        self.appearance = incoming.appearance;
        self.search_engine = incoming.search_engine;
        self.search_custom = incoming.search_custom.trim().to_string();
        self.fix_search();
        self.double_search = incoming.double_search;
        self.sleep_minutes = incoming.sleep_minutes.min(MAX_SLEEP_MINUTES);
        self.live_tabs = incoming.live_tabs.min(MAX_LIVE_TABS);
        // Интерфейс без списка сайтов поле не шлёт — тогда не трогаем.
        if let Some(sites) = incoming.no_sleep_sites {
            self.no_sleep_sites = sleep::clean_sites(&sites);
        }
        self.onboarded |= incoming.onboarded;
        self.force_dark = incoming.force_dark;
        // Интерфейс без этого переключателя поле не шлёт — тогда не трогаем.
        if let Some(on) = incoming.strip_tracking {
            self.strip_tracking = on;
        }
        if let Some(on) = incoming.adblock {
            self.adblock = on;
        }
        if let Some(on) = incoming.adblock_updates {
            self.adblock_updates = on;
        }
        if let Some(on) = incoming.search_suggest {
            self.search_suggest = on;
        }
        if let Some(on) = incoming.helper_ai {
            self.helper_ai = on;
        }
        if let Some(base) = incoming.ai_api_base {
            self.ai_api_base = base.trim().to_string();
        }
        if let Some(key) = incoming.ai_api_key {
            self.ai_api_key = key.trim().to_string();
        }
        if let Some(model) = incoming.ai_model {
            self.ai_model = model.trim().to_string();
        }
        if let Some(on) = incoming.ai_new_chat {
            self.ai_new_chat = on;
        }
        if let Some(on) = incoming.ai_google_header {
            self.ai_google_header = on;
        }
        if let Some(on) = incoming.newtab_frequent {
            self.newtab_frequent = on;
        }
        if let Some(on) = incoming.newtab_single {
            self.newtab_single = on;
        }
        if let Some(on) = incoming.restore_tabs {
            self.restore_tabs = on;
        }
        if let Some(on) = incoming.start_maximized {
            self.start_maximized = on;
        }
        if let Some(gpu) = incoming.gpu {
            self.gpu = gpu;
        }
        if let Some(on) = incoming.ui_cpu {
            self.ui_cpu = on;
        }
        if let Some(agent) = incoming.user_agent {
            self.user_agent = agent;
        }
        if let Some(custom) = incoming.user_agent_custom {
            self.user_agent_custom = custom.trim().to_string();
        }
        if let Some(referer) = incoming.referer {
            self.referer = referer;
        }
        if let Some(custom) = incoming.referer_custom {
            self.referer_custom = custom;
        }
        self.fix_identity();
    }

    /// Блокировка рекламы.
    pub fn adblock(&self) -> crate::adblock::Prefs {
        crate::adblock::Prefs {
            enabled: self.adblock,
            // Свежие списки — после приветствия: до него хватает встроенных, а
            // неподписанная программа, которая в первые секунды первого запуска
            // сама качает файлы, для поведенческих антивирусов похожа на троян.
            updates: self.adblock_updates && self.onboarded,
            sites: self.adblock_sites.clone(),
        }
    }

    /// Подмена User-Agent и Referer для вкладок.
    pub fn identity(&self) -> identity::Prefs {
        identity::Prefs {
            agent: self.user_agent,
            agent_custom: self.user_agent_custom.clone(),
            referer: self.referer,
            referer_custom: self.referer_custom.clone(),
        }
    }

    /// Своя строка — печатный ASCII до 512 знаков, свой Referer — адрес http(s);
    /// без годного своего значения — как есть.
    fn fix_identity(&mut self) {
        if !identity::valid_agent(&self.user_agent_custom) {
            self.user_agent_custom.clear();
        }
        if self.user_agent == Agent::Custom && self.user_agent_custom.is_empty() {
            self.user_agent = Agent::Default;
        }
        self.referer_custom = identity::clean_referer(&self.referer_custom).unwrap_or_default();
        if self.referer == Referer::Custom && self.referer_custom.is_empty() {
            self.referer = Referer::Default;
        }
    }

    /// Куда уходит поиск из адресной строки.
    pub fn search(&self) -> Search<'_> {
        Search {
            engine: self.search_engine,
            custom: &self.search_custom,
        }
    }

    /// Поисковый запрос, если `url` — страница результатов любой системы или своего адреса.
    pub fn query(&self, url: &str) -> Option<String> {
        omnibox::search_query(url, &self.search_custom)
    }

    /// Свой адрес — только http(s) и с `%s`; без годного адреса — DuckDuckGo.
    fn fix_search(&mut self) {
        if !omnibox::valid_template(&self.search_custom) {
            self.search_custom.clear();
        }
        if self.search_engine == Engine::Custom && self.search_custom.is_empty() {
            self.search_engine = Engine::DuckDuckGo;
        }
    }

    fn sanitized(mut self) -> Self {
        self.fix_search();
        self.sleep_minutes = self.sleep_minutes.min(MAX_SLEEP_MINUTES);
        self.live_tabs = self.live_tabs.min(MAX_LIVE_TABS);
        self.no_sleep_sites = sleep::clean_sites(&self.no_sleep_sites);
        self.adblock_sites = sleep::clean_sites(&self.adblock_sites);
        self.translate = self.translate.sanitized();
        // Папка загрузок — только полный путь; остальное — системная «Загрузки».
        if !std::path::Path::new(self.download_dir.trim()).is_absolute() {
            self.download_dir.clear();
        }
        self.fix_identity();
        if crate::ipc::parse_hex(&self.colors.window).is_none()
            || crate::ipc::parse_hex(&self.colors.page).is_none()
        {
            self.colors = ThemeColors::default();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(engine: &str, custom: &str) -> serde_json::Result<SettingsIn> {
        serde_json::from_value(serde_json::json!({
            "appearance": {},
            "double_search": true,
            "sleep_minutes": 5,
            "live_tabs": 3,
            "search_engine": engine,
            "search_custom": custom,
        }))
    }

    #[test]
    fn applies_search_engine() -> serde_json::Result<()> {
        let mut s = Settings::default();
        s.apply(incoming("yandex", "")?);
        assert_eq!(s.search_engine, Engine::Yandex);

        s.apply(incoming("custom", " https://example.com/?q=%s ")?);
        assert_eq!(s.search_engine, Engine::Custom);
        assert_eq!(s.search().custom, "https://example.com/?q=%s");
        assert_eq!(
            s.query("https://example.com/?q=rust").as_deref(),
            Some("rust")
        );

        // Свой адрес без %s или не http(s) — откат на DuckDuckGo.
        for bad in ["https://example.com/", "javascript:alert(%s)", ""] {
            s.apply(incoming("custom", bad)?);
            assert_eq!(s.search_engine, Engine::DuckDuckGo, "{bad}");
            assert!(s.search_custom.is_empty());
        }
        Ok(())
    }

    #[test]
    fn applies_ui_cpu() -> serde_json::Result<()> {
        let mut s = Settings::default();
        assert!(!s.ui_cpu);
        let mut on = incoming("duckduckgo", "")?;
        on.ui_cpu = Some(true);
        s.apply(on);
        assert!(s.ui_cpu);
        // Интерфейс без этого поля его не трогает.
        s.apply(incoming("duckduckgo", "")?);
        assert!(s.ui_cpu);
        Ok(())
    }

    #[test]
    fn applies_identity() -> serde_json::Result<()> {
        let with = |extra: serde_json::Value| -> serde_json::Result<SettingsIn> {
            let mut v = serde_json::json!({
                "appearance": {}, "double_search": true,
                "sleep_minutes": 5, "live_tabs": 3,
            });
            if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
                v.extend(extra.clone());
            }
            serde_json::from_value(v)
        };
        let mut s = Settings::default();
        s.apply(with(serde_json::json!({
            "user_agent": "custom", "user_agent_custom": "  Mozilla/5.0 Test  ",
            "referer": "custom", "referer_custom": "google.com",
        }))?);
        assert_eq!(s.user_agent, Agent::Custom);
        assert_eq!(s.user_agent_custom, "Mozilla/5.0 Test");
        assert_eq!(s.referer, Referer::Custom);
        assert_eq!(s.referer_custom, "https://google.com/");

        // Старый интерфейс без этих полей — ничего не меняется.
        s.apply(with(serde_json::json!({}))?);
        assert_eq!((s.user_agent, s.referer), (Agent::Custom, Referer::Custom));

        // Негодные свои значения — «как есть», неизвестный выбор не трогает прежний.
        s.apply(with(serde_json::json!({
            "user_agent": "custom", "user_agent_custom": "Bad\r\nX: 1",
            "referer": "custom", "referer_custom": "javascript:alert(1)",
        }))?);
        assert_eq!(
            (s.user_agent, s.referer),
            (Agent::Default, Referer::Default)
        );
        assert!(s.user_agent_custom.is_empty() && s.referer_custom.is_empty());
        s.apply(with(
            serde_json::json!({"user_agent": "iphone", "referer": "site"}),
        )?);
        s.apply(with(
            serde_json::json!({"user_agent": "netscape", "referer": 1}),
        )?);
        assert_eq!((s.user_agent, s.referer), (Agent::Iphone, Referer::Site));

        // Файл настроек с мусором читается целиком.
        let file = r#"{"user_agent":"netscape","referer":"custom","referer_custom":"","sleep_minutes":30}"#;
        let s = serde_json::from_str::<Settings>(file)?.sanitized();
        assert_eq!(
            (s.user_agent, s.referer),
            (Agent::Default, Referer::Default)
        );
        assert_eq!(s.sleep_minutes, 30);
        Ok(())
    }

    #[test]
    fn sanitises_sleep_settings() -> serde_json::Result<()> {
        let with = |extra: serde_json::Value| -> serde_json::Result<SettingsIn> {
            let mut v = serde_json::json!({
                "appearance": {}, "double_search": true,
                "sleep_minutes": 5, "live_tabs": 3,
            });
            if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
                v.extend(extra.clone());
            }
            serde_json::from_value(v)
        };
        let mut s = Settings::default();
        assert!(s.no_sleep_sites.is_empty());
        s.apply(with(serde_json::json!({
            "live_tabs": 25, "sleep_minutes": 100_000,
            "no_sleep_sites": [" https://www.YouTube.com/watch ", "junk", "youtube.com", "m.vk.com"],
        }))?);
        assert_eq!(s.live_tabs, 25);
        assert_eq!(s.sleep_minutes, MAX_SLEEP_MINUTES);
        assert_eq!(s.no_sleep_sites, ["youtube.com", "m.vk.com"]);
        // Больше 30 — 30; 0 — без ограничения.
        s.apply(with(serde_json::json!({"live_tabs": 500}))?);
        assert_eq!(s.live_tabs, MAX_LIVE_TABS);
        s.apply(with(serde_json::json!({"live_tabs": 0}))?);
        assert_eq!(s.live_tabs, 0);
        // Без поля список не трогают, пустой — очищает.
        assert_eq!(s.no_sleep_sites, ["youtube.com", "m.vk.com"]);
        s.apply(with(serde_json::json!({"no_sleep_sites": []}))?);
        assert!(s.no_sleep_sites.is_empty());

        // Файл: мусор в списке выброшен, лимит живых вкладок урезан, остальное цело.
        let file = r#"{"live_tabs":99,"sleep_minutes":30,"no_sleep_sites":["WWW.GitHub.com",7,"ftp://x.org","github.com"]}"#;
        let s = serde_json::from_str::<Settings>(file)?.sanitized();
        assert_eq!(s.live_tabs, MAX_LIVE_TABS);
        assert_eq!(s.sleep_minutes, 30);
        assert_eq!(s.no_sleep_sites, ["github.com"]);
        let s =
            serde_json::from_str::<Settings>(r#"{"no_sleep_sites":{"a":1},"sleep_minutes":30}"#)?
                .sanitized();
        assert!(s.no_sleep_sites.is_empty());
        assert_eq!(s.sleep_minutes, 30);
        // Старый файл без списка.
        let old = serde_json::from_str::<Settings>(r#"{"live_tabs":0}"#)?.sanitized();
        assert!(old.no_sleep_sites.is_empty());
        assert_eq!(old.live_tabs, 0);
        Ok(())
    }

    #[test]
    fn new_ai_chat_by_default() -> serde_json::Result<()> {
        assert!(Settings::default().ai_new_chat);
        // Файл настроек прежних версий: без поля — включено.
        let old = serde_json::from_str::<Settings>(r#"{"double_search":false}"#)?.sanitized();
        assert!(old.ai_new_chat);
        let off = serde_json::from_str::<Settings>(r#"{"ai_new_chat":false}"#)?.sanitized();
        assert!(!off.ai_new_chat);
        assert_eq!(serde_json::to_value(&off)?["ai_new_chat"], false);

        let with = |on: Option<bool>| -> serde_json::Result<SettingsIn> {
            let mut v = incoming("duckduckgo", "")?;
            v.ai_new_chat = on;
            Ok(v)
        };
        let mut s = Settings::default();
        s.apply(with(Some(false))?);
        assert!(!s.ai_new_chat);
        // Интерфейс без переключателя поле не шлёт — не трогаем.
        s.apply(with(None)?);
        assert!(!s.ai_new_chat);
        s.apply(with(Some(true))?);
        assert!(s.ai_new_chat);
        Ok(())
    }

    #[test]
    fn google_header_hidden_by_default() -> serde_json::Result<()> {
        assert!(!Settings::default().ai_google_header);
        // Файл настроек прежних версий: без поля — спрятана.
        let old = serde_json::from_str::<Settings>(r#"{"ai_new_chat":false}"#)?.sanitized();
        assert!(!old.ai_google_header);
        let on = serde_json::from_str::<Settings>(r#"{"ai_google_header":true}"#)?.sanitized();
        assert!(on.ai_google_header);
        assert_eq!(serde_json::to_value(&on)?["ai_google_header"], true);

        let with = |on: Option<bool>| -> serde_json::Result<SettingsIn> {
            let mut v = incoming("duckduckgo", "")?;
            v.ai_google_header = on;
            Ok(v)
        };
        let mut s = Settings::default();
        s.apply(with(Some(true))?);
        assert!(s.ai_google_header);
        // Интерфейс без переключателя поле не шлёт — не трогаем.
        s.apply(with(None)?);
        assert!(s.ai_google_header);
        s.apply(with(Some(false))?);
        assert!(!s.ai_google_header);
        Ok(())
    }

    #[test]
    fn newtab_frequent_on_by_default() -> serde_json::Result<()> {
        assert!(Settings::default().newtab_frequent);
        // Файл настроек прежних версий: без поля — частые сайты на месте.
        let old = serde_json::from_str::<Settings>(r#"{"ai_new_chat":false}"#)?.sanitized();
        assert!(old.newtab_frequent);
        let off = serde_json::from_str::<Settings>(r#"{"newtab_frequent":false}"#)?.sanitized();
        assert!(!off.newtab_frequent);
        assert_eq!(serde_json::to_value(&off)?["newtab_frequent"], false);

        let with = |on: Option<bool>| -> serde_json::Result<SettingsIn> {
            let mut v = incoming("duckduckgo", "")?;
            v.newtab_frequent = on;
            Ok(v)
        };
        let mut s = Settings::default();
        s.apply(with(Some(false))?);
        assert!(!s.newtab_frequent);
        // Интерфейс без переключателя поле не шлёт — не трогаем.
        s.apply(with(None)?);
        assert!(!s.newtab_frequent);
        s.apply(with(Some(true))?);
        assert!(s.newtab_frequent);
        Ok(())
    }

    #[test]
    fn unknown_engine_keeps_other_settings() -> serde_json::Result<()> {
        let file =
            r#"{"search_engine":"altavista","search_custom":"ftp://x/%s","sleep_minutes":30}"#;
        let s = serde_json::from_str::<Settings>(file)?.sanitized();
        assert_eq!(s.search_engine, Engine::DuckDuckGo);
        assert!(s.search_custom.is_empty());
        assert_eq!(s.sleep_minutes, 30);
        // Старый файл без поисковой системы.
        let old = serde_json::from_str::<Settings>(r#"{"double_search":false}"#)?;
        assert_eq!(old.search_engine, Engine::DuckDuckGo);
        Ok(())
    }

    #[test]
    fn ai_api_settings_apply() -> serde_json::Result<()> {
        assert!(Settings::default().ai_api_base.is_empty());
        let with = |extra: serde_json::Value| -> serde_json::Result<SettingsIn> {
            let mut v = serde_json::json!({
                "appearance": {}, "double_search": true,
                "sleep_minutes": 5, "live_tabs": 3,
            });
            if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
                v.extend(extra.clone());
            }
            serde_json::from_value(v)
        };
        let mut s = Settings::default();
        s.apply(with(serde_json::json!({
            "ai_api_base": " https://api.openai.com/v1 ",
            "ai_api_key": " sk-test ",
            "ai_model": " gpt-4o-mini ",
        }))?);
        assert_eq!(s.ai_api_base, "https://api.openai.com/v1");
        assert_eq!(s.ai_api_key, "sk-test");
        assert_eq!(s.ai_model, "gpt-4o-mini");
        // Интерфейс без полей их не трогает.
        s.apply(with(serde_json::json!({}))?);
        assert_eq!(s.ai_api_base, "https://api.openai.com/v1");
        assert_eq!(s.ai_model, "gpt-4o-mini");
        Ok(())
    }
}
