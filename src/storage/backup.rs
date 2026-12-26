use std::{fs, io::Read, path::Path};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Paths, bookmarks::{Bookmark, Bookmarks}, session::Session, write_json_compact};
use crate::settings::Settings;

const FORMAT: &str = "astra-backup-v1";
const PENDING: &str = "restore-pending.json";
const ROLLBACK: &str = "restore-rollback.json";
const ORIGINALS: &str = "restore-originals";
const PROFILE_FILES: [&str; 3] = [crate::settings::FILE, super::bookmarks::FILE, super::session::FILE];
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

pub enum RestoreOutcome {
    None,
    Applied,
    RolledBack,
    Failed(anyhow::Error),
}

fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn clear_originals(dir: &Path) {
    for name in PROFILE_FILES {
        let _ = remove_if_present(&dir.join(name));
    }
    let _ = fs::remove_dir(dir);
}

fn rollback(paths: &Paths, journal: &Path) -> Result<()> {
    let existed: [bool; 3] = serde_json::from_reader(fs::File::open(journal)?)?;
    let originals = paths.root.join(ORIGINALS);
    for (name, existed) in PROFILE_FILES.into_iter().zip(existed) {
        let path = paths.root.join(name);
        let original = originals.join(name);
        if !existed {
            remove_if_present(&path)?;
        } else if original.try_exists()? && fs::read(&path).ok().as_deref() != Some(&fs::read(&original)?) {
            // Renaming the prepared copy needs no space for another file's contents.
            fs::rename(&original, &path)?;
        }
    }
    fs::remove_file(journal)?;
    clear_originals(&originals);
    Ok(())
}

/// Run under the profile lock. The journal survives a process exit between writes.
pub fn apply_pending(paths: &Paths) -> Result<RestoreOutcome> {
    let journal = paths.root.join(ROLLBACK);
    if journal.try_exists()? {
        rollback(paths, &journal).context("Не удалось завершить откат резервной копии")?;
        return Ok(RestoreOutcome::RolledBack);
    }

    match start_restore(paths, &journal) {
        Ok(outcome) => Ok(outcome),
        Err(err) => {
            if journal.try_exists()? {
                rollback(paths, &journal).with_context(|| {
                    format!("Не удалось откатить восстановление резервной копии (ошибка восстановления: {err:#})")
                })?;
            } else {
                clear_originals(&paths.root.join(ORIGINALS));
            }
            Ok(RestoreOutcome::Failed(err))
        }
    }
}

fn start_restore(paths: &Paths, journal: &Path) -> Result<RestoreOutcome> {
    let pending = paths.root.join(PENDING);
    if !pending.try_exists()? {
        return Ok(RestoreOutcome::None);
    }
    let backup = Backup::read(&pending);
    // Consume the request before changing any live data. The selected export is left intact.
    fs::remove_file(&pending).context("Не удалось убрать отложенный запрос восстановления")?;
    let backup = backup?;
    let originals = paths.root.join(ORIGINALS);
    super::private_dir(&originals)?;
    let mut existed = [false; 3];
    for (name, existed) in PROFILE_FILES.into_iter().zip(&mut existed) {
        let path = paths.root.join(name);
        let copy = originals.join(name);
        match fs::read(&path) {
            Ok(contents) => {
                super::write_bytes(&copy, &contents)?;
                *existed = true;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => remove_if_present(&copy)?,
            Err(err) => return Err(err).with_context(|| format!("Не удалось прочитать {}", path.display())),
        }
    }
    write_json_compact(journal, &existed)?;
    backup.settings.save(paths)?;
    Bookmarks::from_items(backup.bookmarks).save(paths)?;
    backup.session.normalized().unwrap_or_default().save(paths)?;
    fs::remove_file(journal)?;
    clear_originals(&originals);
    Ok(RestoreOutcome::Applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn locked_bookmarks_roll_back_settings_without_retrying_import() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;

        let temp = tempfile::tempdir()?;
        let paths = Paths { root: temp.path().to_owned() };
        let settings = paths.root.join(crate::settings::FILE);
        let bookmarks = paths.root.join("bookmarks.json");
        let original = br#"{"unknown_setting":true,"search_suggest":false}"#;
        fs::write(&settings, original)?;
        fs::write(&bookmarks, b"[]")?;
        let locked = fs::OpenOptions::new().read(true).share_mode(1).open(&bookmarks)?;
        Backup::new(Settings::default(), &[], Session::default()).stage(&paths)?;

        assert!(matches!(apply_pending(&paths)?, RestoreOutcome::Failed(_)));
        assert_eq!(fs::read(settings)?, original);
        assert_eq!(fs::read(bookmarks)?, b"[]");
        drop(locked);
        assert!(matches!(apply_pending(&paths)?, RestoreOutcome::None));
        Ok(())
    }

    #[test]
    fn interrupted_restore_recovers_original_files_at_next_start() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let paths = Paths { root: temp.path().to_owned() };
        let [settings, bookmarks, session] = PROFILE_FILES.map(|name| paths.root.join(name));
        let originals = paths.root.join(ORIGINALS);
        fs::create_dir(&originals)?;
        fs::write(originals.join(PROFILE_FILES[0]), "{\n  \"unknown\": true\n}")?;
        fs::write(originals.join(PROFILE_FILES[2]), b"original session")?;
        write_json_compact(&paths.root.join(ROLLBACK), &[true, false, true])?;
        fs::write(&settings, b"imported settings")?;
        fs::write(&bookmarks, b"imported bookmarks")?;
        fs::write(&session, b"original session")?;

        assert!(matches!(apply_pending(&paths)?, RestoreOutcome::RolledBack));
        assert_eq!(fs::read_to_string(settings)?, "{\n  \"unknown\": true\n}");
        assert!(!bookmarks.exists());
        assert_eq!(fs::read(session)?, b"original session");
        assert!(matches!(apply_pending(&paths)?, RestoreOutcome::None));
        Ok(())
    }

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
        assert!(matches!(apply_pending(&paths)?, RestoreOutcome::Applied));
        assert!(matches!(apply_pending(&paths)?, RestoreOutcome::None));
        assert!(!Settings::load(&paths).search_suggest);
        assert!(Settings::load(&paths).download_dir.is_empty());
        assert_eq!(Bookmarks::load(&paths).items(), &[expected]);
        assert_eq!(Session::load(&paths).unwrap().tabs[0].url, "https://example.com/tab");
        assert_eq!(fs::read(marker)?, b"vault marker");
        Ok(())
    }
}
