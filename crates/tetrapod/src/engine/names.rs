//! Paths written by other devices, made safe to create. A path is cut into its
//! parts, each part is cleaned alone, and nothing that climbs is kept: whatever
//! was sent, the result stays under the folder it is joined to.

use super::clean;
use localsend::util::filename::{self, Rules};

/// The longest file name, in bytes, on the usual file systems.
const LONGEST: usize = 255;

/// The most folders a path can have, the file itself included.
const DEEPEST: usize = 32;

/// The folder where git keeps a repository, with programs that it runs.
pub const REPOSITORY: &str = ".git";

/// Whether a path goes into a repository, written in any way that a disk takes
/// for the same name.
pub fn is_in_repository(parts: &[String]) -> bool {
    parts.iter().any(|part| {
        // Some disks of Apple do not see the two joiners.
        let seen: String = part.chars().filter(|c| !clean::is_joiner(*c)).collect();
        // A USB stick, and Windows, leave out what is at the end.
        let seen = seen.trim_end_matches(['.', ' ']);
        // The second is the short name that Windows gives to the first.
        seen.eq_ignore_ascii_case(REPOSITORY) || seen.eq_ignore_ascii_case("git~1")
    })
}

/// The parts of the path a device sent: folders, then the file. Never empty.
pub fn parts(sent: &str) -> Vec<String> {
    let mut parts: Vec<String> = sent
        .split(['/', '\\'])
        .filter(|part| !is_drive(part))
        .map(part)
        .filter(|part| !matches!(part.as_str(), "" | "." | ".."))
        .collect();
    if parts.len() > DEEPEST {
        parts.drain(DEEPEST - 1..parts.len() - 1);
    }
    if parts.is_empty() {
        // The placeholder of the core.
        parts.push(filename::sanitize("", Rules::current()));
    }
    parts
}

fn is_drive(part: &str) -> bool {
    matches!(part.as_bytes(), [letter, b':'] if letter.is_ascii_alphabetic())
}

fn part(sent: &str) -> String {
    let visible: String = sent.chars().filter(|c| !clean::is_deceptive(*c)).collect();
    let name = filename::normalize(visible.trim());
    if matches!(name.as_str(), "" | "." | "..") {
        return String::new();
    }
    // `rm *` in the folder would read a leading dash as an option.
    let name = match name.strip_prefix('-') {
        Some(rest) => format!("_{rest}"),
        None => name,
    };
    filename::sanitize(&fitted(&name, ""), Rules::current())
}

/// The same path without what some disk would refuse: a USB stick takes no
/// `12:30.png`, which Linux allows.
pub fn for_any_disk(parts: &[String]) -> Vec<String> {
    parts
        .iter()
        .map(|part| filename::sanitize(part, Rules::Universal))
        .collect()
}

/// `name` with a number, as a file manager writes it: `photo (1).jpg`. The
/// name itself for 0.
pub fn numbered(name: &str, number: u32) -> String {
    match number {
        0 => name.to_string(),
        number => fitted(name, &format!(" ({number})")),
    }
}

/// `name` with `suffix` before its extension, the stem cut so that the whole
/// fits in a file name.
fn fitted(name: &str, suffix: &str) -> String {
    let (stem, extension) = split_extension(name);
    let room = LONGEST - suffix.len() - extension.len();
    let mut end = stem.len().min(room);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{suffix}{extension}", &stem[..end])
}

/// The extension with its dot. A name that only starts with a dot has none, and
/// one that is too long to be an extension is part of the name.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 16 => name.split_at(dot),
        _ => (name, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_its_tree() {
        assert_eq!(parts("Camera/2026/a.jpg"), ["Camera", "2026", "a.jpg"]);
        assert_eq!(parts(r"Camera\2026\a.jpg"), ["Camera", "2026", "a.jpg"]);
        assert_eq!(parts("été/re\u{301}sume\u{301}.txt"), ["été", "résumé.txt"]);
    }

    #[test]
    fn nothing_climbs_out() {
        assert_eq!(parts("../../.bashrc"), [".bashrc"]);
        assert_eq!(parts("/etc/passwd"), ["etc", "passwd"]);
        assert_eq!(parts(r"C:\Windows\x"), ["Windows", "x"]);
        assert_eq!(parts(r"..\..\x"), ["x"]);
        assert_eq!(parts("a/./../b"), ["a", "b"]);
        assert_eq!(parts(".\u{200B}./x"), ["x"], "hidden inside the dots");
        assert_eq!(parts("a/.. /b"), ["a", "b"]);
        for nothing in ["", "/", "..", "../..", "\u{202E}", " "] {
            assert_eq!(parts(nothing), ["untitled"], "{nothing:?}");
        }
    }

    #[test]
    fn a_name_is_only_a_name() {
        assert_eq!(
            parts("$(touch x).png"),
            ["$(touch x).png"],
            "never given to a shell"
        );
        assert_eq!(parts("photo\u{202E}gnp.exe"), ["photognp.exe"]);
        assert_eq!(parts("a\nb\0c"), ["abc"]);
        assert_eq!(parts("-rf"), ["_rf"]);
        #[cfg(windows)]
        assert_eq!(parts("con.txt"), ["_.txt"]);
    }

    #[test]
    fn a_repository_is_seen_under_all_its_names() {
        for sent in [
            ".git",
            "code/.git/hooks/post-checkout",
            "a/.GIT/config",
            "a/.g\u{200C}it/x",
            "a/.g\u{200B}it/x",
            "a/GIT~1/x",
        ] {
            assert!(is_in_repository(&parts(sent)), "{sent:?}");
        }
        // Under Windows, `parts` has written them in another way already.
        for name in [".git.", ".git. .", ".git.\u{200C}.", "GIT~1 "] {
            assert!(is_in_repository(&[name.to_string()]), "{name:?}");
        }
        for sent in [".gitignore", "git/a", "a.git", ".github/x"] {
            assert!(!is_in_repository(&parts(sent)), "{sent:?}");
        }
    }

    #[test]
    fn a_usb_stick_gets_names_it_takes() {
        let parts = ["12:30?".to_string(), "é \"a\".jpg".to_string()];
        assert_eq!(for_any_disk(&parts), ["12_30_", "é _a_.jpg"]);
    }

    #[test]
    fn a_name_too_long_keeps_its_extension() {
        let long = format!("{}.jpeg", "é".repeat(300));
        let cut = parts(&long).remove(0);
        assert!(cut.len() <= LONGEST && cut.ends_with("é.jpeg"));

        let numbered = numbered(&cut, 12);
        assert!(numbered.len() <= LONGEST && numbered.ends_with("é (12).jpeg"));
        assert!(parts(&"x".repeat(100_000))[0].len() == LONGEST);
        assert!(parts(&format!("a.{}", "b".repeat(400)))[0].len() == LONGEST);
    }

    #[test]
    fn a_path_too_deep_keeps_its_file() {
        let deep = parts(&format!("{}end.txt", "d/".repeat(5000)));
        assert_eq!(deep.len(), DEEPEST);
        assert_eq!(deep.last().unwrap(), "end.txt");
    }

    #[test]
    fn a_number_goes_before_the_extension() {
        assert_eq!(numbered("photo.jpg", 0), "photo.jpg");
        assert_eq!(numbered("photo.jpg", 1), "photo (1).jpg");
        assert_eq!(numbered("Camera", 2), "Camera (2)");
        assert_eq!(numbered(".bashrc", 1), ".bashrc (1)");
    }
}
