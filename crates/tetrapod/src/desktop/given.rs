//! What another program gives, dropped on the window or copied: a list of
//! addresses, or a text.

use localsend::reqwest::Url;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Given {
    /// Files and folders of this computer, and how many of the list are not.
    Files {
        paths: Vec<PathBuf>,
        left: usize,
    },
    /// A text that is nothing but the path of a file that exists. What the user
    /// means is not sure.
    Path {
        path: PathBuf,
        text: String,
    },
    Text(String),
    Nothing(Why),
}

/// Why there is nothing to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Empty,
    /// Files of another computer, or of a phone that is plugged in.
    Elsewhere,
    TooLong,
    TooSlow,
    Unreadable,
}

/// Reads a `text/uri-list`: one address on each line, those of files with their
/// signs written as `%20`. Web addresses make a text.
pub fn addresses(list: &[u8]) -> Given {
    let list = String::from_utf8_lossy(list);
    let lines = list.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let (mut paths, mut links, mut left) = (Vec::new(), Vec::new(), 0);
    for line in lines {
        match Url::parse(line) {
            Ok(address) if address.scheme() == "file" => match file(address) {
                Some(path) => paths.push(path),
                None => left += 1,
            },
            Ok(address) if matches!(address.scheme(), "http" | "https") => links.push(line),
            _ => left += 1,
        }
    }
    if !paths.is_empty() {
        left += links.len();
        Given::Files { paths, left }
    } else if !links.is_empty() {
        Given::Text(links.join("\n"))
    } else if left > 0 {
        Given::Nothing(Why::Elsewhere)
    } else {
        Given::Nothing(Why::Empty)
    }
}

/// The path of a file of this computer.
fn file(mut address: Url) -> Option<PathBuf> {
    if let Some(host) = address.host_str() {
        let own = gethostname::gethostname();
        if !host.eq_ignore_ascii_case(&own.to_string_lossy()) {
            // A server, on Windows.
            return cfg!(windows).then(|| address.to_file_path().ok())?;
        }
        address.set_host(Some("localhost")).ok()?;
    }
    let path = address.to_file_path().ok()?;
    // No file can have such a name, and the system would cut it there.
    let has_null = path.as_os_str().as_encoded_bytes().contains(&0);
    (!has_null).then_some(path)
}

/// Reads a text. Asks the disk whether it is a path, so not for the thread of
/// the window.
pub fn text(text: String) -> Given {
    if text.trim().is_empty() {
        return Given::Nothing(Why::Empty);
    }
    let home = dirs::home_dir();
    match path_of(&text, home.as_deref()).filter(|path| path.exists()) {
        Some(path) => Given::Path { path, text },
        None => Given::Text(text),
    }
}

/// The path that is all of `text`, as file managers and terminals write it.
fn path_of(text: &str, home: Option<&Path>) -> Option<PathBuf> {
    let line = text.trim();
    if line.contains(['\n', '\r', '\0']) {
        return None;
    }
    let quoted = ['\'', '"'].into_iter().find_map(|quote| {
        let inside = line.strip_prefix(quote)?.strip_suffix(quote)?;
        (!inside.contains(quote)).then_some(inside)
    });
    let line = quoted.unwrap_or(line);
    if line.starts_with("file:") {
        return file(Url::parse(line).ok()?);
    }
    let path = match line.strip_prefix("~/") {
        Some(rest) => home?.join(rest),
        None => PathBuf::from(line),
    };
    // A single slash is a sign of punctuation, and nobody means the whole disk.
    (path.is_absolute() && path.parent().is_some()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn files(paths: &[&str], left: usize) -> Given {
        let paths = paths.iter().map(PathBuf::from).collect();
        Given::Files { paths, left }
    }

    #[cfg(unix)]
    #[test]
    fn a_list_of_a_file_manager_gives_its_files() {
        let list = b"# copied\r\nfile:///home/ada/%C3%A9t%C3%A9%201.txt\r\n\
            file:///tmp/a%23b%3Fc%2541.txt\r\nfile://localhost/srv/x\r\n\r\nfile:/old/kde\r\n";
        let wanted = [
            "/home/ada/été 1.txt",
            "/tmp/a#b?c%41.txt",
            "/srv/x",
            "/old/kde",
        ];
        assert_eq!(addresses(list), files(&wanted, 0));

        // This computer by its name, and a name that is not text.
        let host = gethostname::gethostname();
        let own = format!("file://{}/a%FFb", host.to_string_lossy());
        let raw = std::os::unix::ffi::OsStringExt::from_vec(b"/a\xFFb".to_vec());
        let raw: std::ffi::OsString = raw;
        let own = addresses(own.as_bytes());
        let paths = vec![raw.into()];
        assert_eq!(own, Given::Files { paths, left: 0 });
    }

    #[cfg(unix)]
    #[test]
    fn what_is_not_on_this_computer_is_counted() {
        let list = b"file:///a\nsmb://nas/b\nfile://another-host/c\nhttps://example.org\n";
        assert_eq!(addresses(list), files(&["/a"], 3));
        let phone = b"mtp://Pixel/DCIM\nfile://another-host/c";
        assert_eq!(addresses(phone), Given::Nothing(Why::Elsewhere));
        // Names that no file can have.
        assert_eq!(
            addresses(b"file:///a%00b\nnot an address"),
            Given::Nothing(Why::Elsewhere)
        );
        assert_eq!(addresses(b"# nothing\r\n\r\n"), Given::Nothing(Why::Empty));
    }

    #[test]
    fn a_link_of_a_browser_is_a_text() {
        let links = "https://example.org/a?b=c%20d\r\nhttp://example.org/";
        let text = "https://example.org/a?b=c%20d\nhttp://example.org/";
        assert_eq!(addresses(links.as_bytes()), Given::Text(text.to_string()));
    }

    #[test]
    fn a_long_list_is_read_at_once() {
        let line = "file:///home/ada/Images/Vacances%20d%27hiver/IMG_0001.jpg\n";
        #[cfg(windows)]
        let line = line.replace("///", "///C:/");
        let list = line.repeat(1024 * 1024 / line.len());
        let begun = std::time::Instant::now();
        let Given::Files { paths, left: 0 } = addresses(list.as_bytes()) else {
            panic!("not files")
        };
        assert_eq!(paths.len(), list.lines().count());
        assert!(begun.elapsed().as_secs() < 5, "{:?}", begun.elapsed());
    }

    #[cfg(unix)]
    #[test]
    fn a_text_is_a_path_only_when_it_is_nothing_else() {
        let home = Path::new("/home/ada");
        let path = |text: &str| path_of(text, Some(home)).map(|path| path.display().to_string());
        let is = |text: &str| path(text).unwrap();
        assert_eq!(is(" /home/ada/a b.txt\n"), "/home/ada/a b.txt");
        assert_eq!(is("'/home/ada/a b.txt'"), "/home/ada/a b.txt");
        assert_eq!(is("~/a.txt"), "/home/ada/a.txt");
        assert_eq!(is("file:///home/ada/a%20b"), "/home/ada/a b");
        for text in ["/", "a.txt", "/a\n/b", "see /a", "https://a.b/c", "'"] {
            assert_eq!(path(text), None, "{text:?}");
        }

        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("there");
        std::fs::write(&file, "x").unwrap();
        let typed = file.display().to_string();
        assert_eq!(
            text(typed.clone()),
            Given::Path {
                path: file,
                text: typed.clone()
            }
        );
        let gone = format!("{typed}-gone");
        assert_eq!(text(gone.clone()), Given::Text(gone));
        assert_eq!(text(" \n".to_string()), Given::Nothing(Why::Empty));
    }
}
