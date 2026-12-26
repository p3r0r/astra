use std::{fs, io::Read, path::Path};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Paths, bookmarks::{Bookmark, Bookmarks}, session::Session, write_json_compact};
use crate::settings::Settings;

const FORMAT: &str = "astra-backup-v1";
const PENDING: &str = "restore-pending.json";
const MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub struct Backup {
    format: String,
    settings: Settings,
    bookmarks: Vec<Bookmark>,
    session: Session,
}

impl Backup {
    pub fn new(mut settings: Settings, bookmarks: &[Bookmark], mut session: Session) -> Self {
        settings.download_dir.clear();
        settings.appearance.remove("bgImage");
        for window in &mut session.windows {
            window.place = None;
        }
        let mut bookmarks = bookmarks.to_vec();
        for bookmark in &mut bookmarks {
            strip_userinfo(&mut bookmark.url);
        }
        for tab in &mut session.tabs {
            strip_userinfo(&mut tab.url);
        }
        Self { format: FORMAT.into(), settings, bookmarks, session }
    }

    pub fn read(path: &Path) -> Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(path)?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_BYTES, "Резервная копия больше 32 МиБ");
        let backup: Self = serde_json::from_slice(&bytes).context("Не удалось прочитать резервную копию Astra")?;
        ensure!(backup.format == FORMAT, "Неизвестный формат резервной копии Astra");
        Ok(backup)
    }

    pub fn export(&self, path: &Path) -> Result<()> {
        let parent = path.parent().context("У файла нет папки")?;
        let bytes = serde_json::to_vec(self)?;
        ensure!(bytes.len() as u64 <= MAX_BYTES, "Резервная копия больше 32 МиБ");
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }

    pub fn stage(&self, paths: &Paths) -> Result<()> {
        write_json_compact(&paths.root.join(PENDING), self)
    }
}

fn strip_userinfo(address: &mut String) {
    if let Ok(mut url) = url::Url::parse(address)
        && (!url.username().is_empty() || url.password().is_some())
    {
        let _ = url.set_password(None);
        let _ = url.set_username("");
        *address = url.into();
    }
}

/// Run under the profile lock before opening the browser. A failed write is retried
/// from the original staged file at the next launch.
pub fn apply_pending(paths: &Paths) -> Result<bool> {
    let path = paths.root.join(PENDING);
    if !path.try_exists()? {
        return Ok(false);
    }
    let backup = Backup::read(&path)?;
    backup.settings.save(paths)?;
    Bookmarks::from_items(backup.bookmarks).save(paths)?;
    backup.session.normalized().unwrap_or_default().save(paths)?;
    fs::remove_file(path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_replaces_selected_profile_data_only() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let paths = Paths { root: temp.path().to_owned() };
        let file = temp.path().join("backup.json");
        let marker = temp.path().join("vault.json");
        fs::write(&marker, b"vault marker")?;
        let mut settings = Settings::default();
        settings.download_dir = "machine path".into();
        settings.search_suggest = false;
        let mut bookmark = Bookmark { url: "https://example.com/".into(), title: "Test".into(), folder: "Folder".into(), added: 0 };
        let session = serde_json::from_str(r#"{"active":0,"tabs":[{"url":"https://user:secret@example.com/tab","title":"Restored"}]}"#)?;
        let expected = bookmark.clone();
        bookmark.url = "https://user:secret@example.com/".into();
        Backup::new(settings, &[bookmark], session).export(&file)?;
        assert!(!fs::read_to_string(&file)?.contains("secret"));
        Backup::read(&file)?.stage(&paths)?;
        assert!(apply_pending(&paths)?);
        assert!(!apply_pending(&paths)?);
        assert!(!Settings::load(&paths).search_suggest);
        assert!(Settings::load(&paths).download_dir.is_empty());
        assert_eq!(Bookmarks::load(&paths).items(), &[expected]);
        assert_eq!(Session::load(&paths).unwrap().tabs[0].url, "https://example.com/tab");
        assert_eq!(fs::read(marker)?, b"vault marker");
        Ok(())
    }
}
