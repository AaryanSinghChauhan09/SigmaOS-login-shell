#![forbid(unsafe_code)]
//! SigmaOS-login-shell: real login-shell management (chsh-style).
//!
//! Reads/writes the shell field in `/etc/passwd` for local users,
//! validates against `/etc/shells`, and lists users/shells.
//! Inspired by `chsh` from shadow-utils.
//!
//! Env overrides (tests):
//!   SIGMAOS_PASSWD    — passwd file (default /etc/passwd)
//!   SIGMAOS_SHELLS    — shells file (default /etc/shells)

use std::fmt;
use std::fs;
use std::path::PathBuf;

/// A passwd entry (only fields we need).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswdEntry {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub gecos: String,
    pub home: String,
    pub shell: String,
}

#[derive(Debug)]
pub enum ShellError {
    Io(std::io::Error),
    NotFound(String),
    InvalidShell(String),
    Parse(String),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::NotFound(u) => write!(f, "user not found: {u}"),
            Self::InvalidShell(s) => write!(f, "shell not in /etc/shells: {s}"),
            Self::Parse(m) => write!(f, "parse error: {m}"),
        }
    }
}

impl std::error::Error for ShellError {}

impl From<std::io::Error> for ShellError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

fn passwd_path() -> PathBuf {
    std::env::var_os("SIGMAOS_PASSWD")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/etc/passwd"))
}

fn shells_path() -> PathBuf {
    std::env::var_os("SIGMAOS_SHELLS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/etc/shells"))
}

/// Parse one passwd line into an entry.
pub fn parse_passwd_line(line: &str) -> Result<Option<PasswdEntry>, ShellError> {
    let t = line.trim_end_matches('\n').trim_end_matches('\r');
    if t.is_empty() || t.starts_with('#') {
        return Ok(None);
    }
    let f: Vec<&str> = t.split(':').collect();
    if f.len() < 7 {
        return Err(ShellError::Parse(format!("bad passwd line: {t}")));
    }
    Ok(Some(PasswdEntry {
        name: f[0].to_string(),
        uid: f[2]
            .parse()
            .map_err(|_| ShellError::Parse(format!("bad uid: {}", f[2])))?,
        gid: f[3]
            .parse()
            .map_err(|_| ShellError::Parse(format!("bad gid: {}", f[3])))?,
        gecos: f[4].to_string(),
        home: f[5].to_string(),
        shell: f[6].to_string(),
    }))
}

/// All passwd entries.
pub fn list_users() -> Result<Vec<PasswdEntry>, ShellError> {
    let text = fs::read_to_string(passwd_path())?;
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        match parse_passwd_line(line) {
            Ok(Some(e)) => out.push(e),
            Ok(None) => {}
            Err(e) => {
                return Err(ShellError::Parse(format!("line {}: {e}", i + 1)));
            }
        }
    }
    Ok(out)
}

/// Valid login shells from /etc/shells (missing file → allow all).
pub fn valid_shells() -> Vec<String> {
    match fs::read_to_string(shells_path()) {
        Ok(text) => text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_string)
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Get one user's entry.
pub fn get_user(name: &str) -> Result<PasswdEntry, ShellError> {
    list_users()?
        .into_iter()
        .find(|u| u.name == name)
        .ok_or_else(|| ShellError::NotFound(name.to_string()))
}

/// Users sharing a given shell.
pub fn users_with_shell(shell: &str) -> Result<Vec<PasswdEntry>, ShellError> {
    Ok(list_users()?
        .into_iter()
        .filter(|u| u.shell == shell)
        .collect())
}

/// Set a user's shell (chsh). Validates against /etc/shells when
/// the file exists and is non-empty.
pub fn set_shell(name: &str, shell: &str) -> Result<(), ShellError> {
    // Basic shell path sanity.
    if !shell.starts_with('/') || shell.contains(char::is_whitespace) {
        return Err(ShellError::Parse(format!("bad shell path: {shell}")));
    }
    let shells = valid_shells();
    if !shells.is_empty() && !shells.iter().any(|s| s == shell) {
        return Err(ShellError::InvalidShell(shell.to_string()));
    }
    let path = passwd_path();
    let text = fs::read_to_string(&path)?;
    let mut out = String::with_capacity(text.len());
    let mut found = false;
    for line in text.lines() {
        let mut parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 7 && parts[0] == name {
            parts[6] = shell;
            out.push_str(&parts.join(":"));
            found = true;
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !found {
        return Err(ShellError::NotFound(name.to_string()));
    }
    // Atomic replace.
    let tmp = path.with_extension("passwd.tmp");
    fs::write(&tmp, out)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn fixture(tag: &str) -> (PathBuf, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("sigmaos-shell-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (dir.clone(), dir.join("passwd"))
    }

    #[test]
    fn test_parse_passwd_line() {
        let e = parse_passwd_line("alice:x:1000:1000:Alice:/home/alice:/bin/bash")
            .unwrap()
            .unwrap();
        assert_eq!(e.name, "alice");
        assert_eq!(e.shell, "/bin/bash");
        assert!(parse_passwd_line("# comment").unwrap().is_none());
        assert!(parse_passwd_line("bad:line").is_err());
    }

    #[test]
    fn test_set_shell_roundtrip() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, passwd) = fixture("set");
        fs::write(
            &passwd,
            "root:x:0:0:root:/root:/bin/bash\nalice:x:1000:1000::/home/alice:/bin/sh\n",
        )
        .unwrap();
        let shells = dir.join("shells");
        fs::write(&shells, "/bin/bash\n/bin/sh\n/usr/bin/zsh\n").unwrap();
        std::env::set_var("SIGMAOS_PASSWD", &passwd);
        std::env::set_var("SIGMAOS_SHELLS", &shells);

        set_shell("alice", "/usr/bin/zsh").unwrap();
        assert_eq!(get_user("alice").unwrap().shell, "/usr/bin/zsh");
        // invalid shell rejected
        assert!(matches!(
            set_shell("alice", "/bin/fish"),
            Err(ShellError::InvalidShell(_))
        ));
        // nonexistent user
        assert!(matches!(
            set_shell("bob", "/bin/bash"),
            Err(ShellError::NotFound(_))
        ));
        // users_with_shell
        assert_eq!(users_with_shell("/bin/bash").unwrap().len(), 1);
        std::env::remove_var("SIGMAOS_PASSWD");
        std::env::remove_var("SIGMAOS_SHELLS");
        let _ = fs::remove_dir_all(&dir);
    }
}
