//! Версия Astra и её сравнение.
//!
//! Автообновление удалено: версия нужна только, чтобы профиль не доставался
//! старой копии (см. `handoff`, `refresh`).

use std::sync::LazyLock;

/// Версия: `1.2.3`. Поле беты оставлено для чтения старых записей профиля,
/// но новые сборки всегда выпускные.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32, Option<u32>);

/// Число без знака, не длиннее 9 цифр.
fn number(p: &str) -> Option<u32> {
    (!p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
        .then(|| p.parse().ok())
        .flatten()
}

impl Version {
    /// `v1.2.3` или `1.2.3` (и старые `1.2.3-beta.N`).
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let (main, beta) = match s.split_once("-beta.") {
            Some((main, beta)) => (main, Some(number(beta).filter(|&n| n > 0)?)),
            None => (s, None),
        };
        let mut parts = main.split('.').map(number);
        let version = Self(parts.next()??, parts.next()??, parts.next()??, beta);
        parts.next().is_none().then_some(version)
    }

    /// Версия этой сборки из `CARGO_PKG_VERSION`.
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0, None))
    }

    pub const fn new(major: u32, minor: u32, patch: u32, beta: Option<u32>) -> Self {
        Self(major, minor, patch, beta)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        match self.3 {
            Some(n) => write!(f, "-beta.{n}"),
            None => Ok(()),
        }
    }
}

/// Версия этой сборки строкой, например `0.8.3`.
pub fn current_string() -> &'static str {
    static TEXT: LazyLock<String> = LazyLock::new(|| Version::current().to_string());
    &TEXT
}
