//! Один вызов системного curl для всех сетевых запросов Astra.
//!
//! Своего HTTP-клиента нет: списки рекламы, подсказки поиска, расширения и
//! ответы ИИ качаем через curl.exe из System32 (Windows) или `curl` (Linux).
//! Это системная программа — чужой curl.exe из нашей папки не подставится.

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// curl.exe из System32 (Windows 10 1803 и новее) или `curl` на Linux.
#[cfg(windows)]
fn curl_exe() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join(r"System32\curl.exe"))
        .unwrap_or_else(|| PathBuf::from("curl.exe"))
}

/// Базовая команда: тихо, без пользовательского `.curlrc`, только HTTPS
/// (включая перенаправления), без окна консоли на Windows.
///
/// Вызывающий дописывает свои аргументы. Если нужен обычный HTTP (локальный
/// сервер ИИ), добавь `--proto =http --proto-redir =http` ПОСЛЕ вызова — в curl
/// побеждает последний `--proto`.
pub(crate) fn curl() -> Command {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(curl_exe());
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("curl");
    // `-q` первым: не читать пользовательский .curlrc.
    cmd.args([
        "-q",
        "--silent",
        "--show-error",
        "--connect-timeout",
        "10",
    ])
    .arg("--user-agent")
    .arg(concat!("Astra/", env!("CARGO_PKG_VERSION")))
    .stdin(Stdio::null());
    cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    cmd
}
