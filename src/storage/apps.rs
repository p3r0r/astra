//! Установленные веб-приложения: ярлык запускает Astra с токеном `astra://app/<id>`,
//! а окно приложения открывает сохранённый адрес без браузерной оболочки.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{Paths, read_json, write_json};

const FILE: &str = "apps.json";
const MAX_APPS: usize = 200;
const MAX_NAME_CHARS: usize = 60;
const MAX_URL: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub url: String,
}

impl InstalledApp {
    /// Аргумент ярлыка: по нему запущенная или новая Astra откроет окно приложения.
    pub fn launch_arg(&self) -> String {
        format!("astra://app/{}", self.id)
    }
}

/// Читает реестр из профиля. Битый или чужой файл не должен ронять браузер.
pub fn load(paths: &Paths) -> Vec<InstalledApp> {
    let mut apps: Vec<InstalledApp> = read_json(&paths.root.join(FILE)).unwrap_or_default();
    apps.retain(|a| is_valid_id(&a.id) && normalize_url(&a.url).is_some());
    for app in &mut apps {
        app.url = normalize_url(&app.url).unwrap_or_default();
        app.name = clean_name(&app.name, &app.url);
    }
    apps.truncate(MAX_APPS);
    apps
}

/// Устанавливает страницу как приложение или обновляет уже установленное с тем же адресом.
pub fn install(paths: &Paths, raw_url: &str, title: &str) -> Result<InstalledApp> {
    let Some(url) = normalize_url(raw_url) else {
        bail!("Эту страницу нельзя установить как приложение");
    };
    let app = InstalledApp {
        id: id_for(&url),
        name: clean_name(title, &url),
        url,
    };
    let mut apps = load(paths);
    apps.retain(|a| a.id != app.id);
    if apps.len() >= MAX_APPS {
        apps.remove(0);
    }
    apps.push(app.clone());
    write_json(&paths.root.join(FILE), &apps)?;
    Ok(app)
}

/// Только обычные http(s)-страницы без логина и пароля в адресе.
pub fn normalize_url(raw: &str) -> Option<String> {
    if raw.len() > MAX_URL {
        return None;
    }
    let mut url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_fragment(None);
    let text = url.to_string();
    (text.len() <= MAX_URL).then_some(text)
}

/// Устойчивый ID приложения для адреса (FNV-1a 64): одинаковый адрес — один ярлык.
pub fn id_for(url: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn is_valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Имя для окна и ярлыка: без управляющих символов и запрещённых в именах файлов знаков.
pub fn clean_name(raw: &str, url: &str) -> String {
    let mut name: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let fallback = Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_else(|| "Astra".into());
    let looks_like_url = name.starts_with("http://") || name.starts_with("https://");
    if name.is_empty() || looks_like_url {
        name = fallback;
    }
    let mut short: String = name.chars().take(MAX_NAME_CHARS).collect();
    while short.ends_with([' ', '.']) {
        short.pop();
    }
    if short.is_empty() { "Astra".into() } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_plain_web_pages() {
        assert_eq!(
            normalize_url("https://example.com/watch?v=1#part"),
            Some("https://example.com/watch?v=1".into())
        );
        assert_eq!(normalize_url("http://example.com/"), Some("http://example.com/".into()));
        for bad in [
            "astra://history",
            "file:///C:/secret.html",
            "javascript:alert(1)",
            "data:text/html,hi",
            "https://user:pass@example.com/",
            "https://",
            "not a url",
        ] {
            assert_eq!(normalize_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn names_are_clean_and_have_a_fallback() {
        assert_eq!(clean_name("  My\n App  ", "https://www.example.com/a"), "My App");
        assert_eq!(clean_name("https://example.com/a", "https://www.example.com/a"), "example.com");
        assert_eq!(clean_name("   ", "https://www.example.com/a"), "example.com");
        assert_eq!(clean_name(&"я".repeat(100), "https://example.com/").chars().count(), 60);
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        let a = id_for("https://example.com/");
        assert_eq!(a, id_for("https://example.com/"));
        assert_ne!(a, id_for("https://example.com/other"));
        assert!(is_valid_id(&a));
        assert!(!is_valid_id("../apps.json"));
    }

    #[test]
    fn installing_same_url_updates_one_entry() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = Paths {
            root: dir.path().to_path_buf(),
        };
        let first = install(&paths, "https://example.com/app#one", "First")?;
        let second = install(&paths, "https://example.com/app#two", "Second")?;
        assert_eq!(first.id, second.id);
        assert_eq!(second.url, "https://example.com/app");
        let apps = load(&paths);
        assert_eq!(apps, vec![second]);
        assert!(install(&paths, "astra://settings", "Nope").is_err());
        Ok(())
    }
}
