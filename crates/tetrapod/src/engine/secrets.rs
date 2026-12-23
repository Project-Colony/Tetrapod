//! Files that open something to whoever has them: keys, passwords, vaults. They
//! do not leave before the user has read their names.
//!
//! A closed list. A warning that comes for nothing is soon answered without
//! being read, so a certificate or a presentation called `x.key` gives none: what
//! can be something else is opened and looked at.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path};

/// Folders where everything counts.
const FOLDERS: [&str; 4] = [".ssh", ".gnupg", ".password-store", ".lilypad"];

/// Names of files.
const NAMES: [&str; 4] = [".netrc", ".git-credentials", ".pgpass", ".npmrc"];

/// Files that are nothing else, by their end: vaults of passwords, and
/// certificates with their key.
const ENDS: [&str; 5] = ["kdbx", "lily", "p12", "pfx", "ppk"];

/// How far a file is read to know whether it is a key.
const HEAD: u64 = 2_048;

const SIGNS: [&str; 3] = ["PRIVATE KEY", "AGE-SECRET-KEY-", "LILYPAD_VAULT_V"];

/// Whether `path` is one. Looks at the first signs of a file whose name says too
/// little.
pub fn is_secret(path: &Path) -> bool {
    let Some(name) = path.file_name().map(OsStr::to_string_lossy) else {
        return false;
    };
    let name = name.to_lowercase();
    let end = name.rsplit_once('.').map(|(_, end)| end);
    // The half of a key that is made to be given.
    if end == Some("pub") {
        return false;
    }
    if is_in_secret_folder(path)
        || NAMES.contains(&name.as_str())
        || end.is_some_and(|end| ENDS.contains(&end))
        || is_environment(&name)
    {
        return true;
    }
    let is_doubtful = matches!(end, Some("pem" | "key" | "asc" | "age" | "backup"))
        || (end.is_none() && name.starts_with("id_"));
    is_doubtful && has_sign(path)
}

fn is_in_secret_folder(path: &Path) -> bool {
    let parts = path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(name),
        _ => None,
    });
    let parts: Vec<&OsStr> = parts.collect();
    let folders = &parts[..parts.len().saturating_sub(1)];
    let is_one = |name: &&OsStr| FOLDERS.iter().any(|folder| *name == *folder);
    // The data of Lilypad: its vaults, their copies and its key.
    let is_lilypad = |two: &[&OsStr]| two[0] == "Colony" && two[1] == "Lilypad";
    folders.iter().any(is_one) || folders.windows(2).any(is_lilypad)
}

/// `.env` and `.env.local`, and not the examples that go with the code.
fn is_environment(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(".env") else {
        return false;
    };
    let is_example = |word| matches!(word, "example" | "sample" | "template" | "dist");
    rest.is_empty() || (rest.starts_with('.') && !rest.split('.').any(is_example))
}

fn has_sign(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = File::open(path).and_then(|file| file.take(HEAD).read_to_end(&mut head));
    let head = String::from_utf8_lossy(&head);
    read.is_ok() && SIGNS.iter().any(|sign| head.contains(sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn keys_and_passwords_are_told_from_what_looks_like_them() {
        let root = tempfile::tempdir().unwrap();
        let is = |name: &str, content: &str| {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            is_secret(&path)
        };
        let key = "-----BEGIN OPENSSH PRIVATE KEY-----\n";
        for (name, content) in [
            (".ssh/config", "Host nas"),
            (".gnupg/trustdb.gpg", ""),
            ("site/.env", "KEY=1"),
            ("site/.env.local", "KEY=1"),
            ("id_ed25519", key),
            ("server.pem", "-----BEGIN PRIVATE KEY-----\n"),
            ("tls.key", "-----BEGIN RSA PRIVATE KEY-----\n"),
            ("perso.kdbx", ""),
            ("Perso.LILY", ""),
            (".lilypad/vaults/perso.json", ""),
            (".local/share/Colony/Lilypad/key.json", ""),
            ("perso_20261223.backup", "LILYPAD_VAULT_V2\n"),
            (".git-credentials", ""),
        ] {
            assert!(is(name, content), "{name}");
        }
        for (name, content) in [
            (".ssh/id_ed25519.pub", "ssh-ed25519 AAAA"),
            ("site/.env.example", "KEY="),
            ("site/.environment", ""),
            ("fullchain.pem", "-----BEGIN CERTIFICATE-----\n"),
            ("presentation.key", "PK\u{3}\u{4}"),
            ("id_card.jpg", key),
            ("id_list", "1\n2\n"),
            ("disque.backup", "PGDMP"),
            ("Lilypad/README.md", ""),
            ("secrets.txt", "a novel"),
        ] {
            assert!(!is(name, content), "{name}");
        }
    }
}
