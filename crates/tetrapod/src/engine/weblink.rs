//! The links in a text that came from another device. Nothing is opened by
//! itself, and only `http` and `https` can be opened at all: other addresses
//! start programs.

use localsend::reqwest::Url;

/// The links shown for one text.
const MOST: usize = 5;

/// The longest address that is still a link to read before it is opened.
const LONGEST: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebLink {
    /// The whole address, as it would be opened.
    pub address: String,
    /// Who is there, without what an address can put in front of it to deceive:
    /// `https://bank.example@other.example` is `other.example`.
    pub host: String,
}

/// The links of `text`, each once.
pub fn links(text: &str) -> Vec<WebLink> {
    let mut links: Vec<WebLink> = Vec::new();
    for word in text.split_whitespace() {
        // The marks around it are part of the sentence.
        let start = word.trim_start_matches(['(', '<', '[', '"', '\'', '«', '“', '‘']);
        if let Some(link) = link(without_end(start))
            && !links.contains(&link)
        {
            links.push(link);
            if links.len() == MOST {
                break;
            }
        }
    }
    links
}

/// `word` without the marks that follow it. A bracket stays when it closes one of
/// the address.
fn without_end(mut word: &str) -> &str {
    let marks = [
        '.', ',', ';', ':', '!', '?', '>', ']', '"', '\'', '»', '”', '’', '…',
    ];
    loop {
        let count = |sign| word.matches(sign).count();
        let shorter = if word.ends_with(')') && count(')') > count('(') {
            &word[..word.len() - 1]
        } else {
            word.trim_end_matches(marks)
        };
        if shorter == word {
            return word;
        }
        word = shorter;
    }
}

fn link(word: &str) -> Option<WebLink> {
    let start = word.get(..8.min(word.len()))?.to_ascii_lowercase();
    if word.len() > LONGEST || !(start.starts_with("http://") || start == "https://") {
        return None;
    }
    // Written again by the parser of the browsers: letters of other alphabets
    // that look like ours show as "xn--" in the name.
    let url = Url::parse(word).ok()?;
    let host = url.host_str().filter(|host| !host.is_empty())?.to_string();
    Some(WebLink {
        address: url.into(),
        host,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts(text: &str) -> Vec<String> {
        links(text).into_iter().map(|link| link.host).collect()
    }

    #[test]
    fn only_the_web_is_a_link() {
        assert_eq!(hosts("See https://example.org/a?b=c."), ["example.org"]);
        assert_eq!(hosts("HTTP://Example.org"), ["example.org"]);
        assert_eq!(
            links("(https://example.org/Rust_(language)), https://example.org/Rust_(language)")
                .first()
                .map(|link| link.address.as_str()),
            Some("https://example.org/Rust_(language)")
        );
        for other in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "steam://run/1",
            "example.org",
            "https://",
            "https",
            "httpx://example.org",
            "é",
            "",
        ] {
            assert_eq!(links(other), [], "{other}");
        }
    }

    #[test]
    fn the_name_shown_is_who_is_there() {
        assert_eq!(
            hosts("https://bank.example@other.example/x"),
            ["other.example"]
        );
        assert_eq!(
            hosts(r"https://bank.example\@other.example"),
            ["bank.example"]
        );
        assert_eq!(hosts("https://b\u{430}nk.example"), ["xn--bnk-6cd.example"]);
        let address = &links("https://example.org/a\u{202E}b")[0].address;
        assert!(address.is_ascii(), "{address}");
    }

    #[test]
    fn a_text_full_of_links_shows_the_first_ones() {
        let text: Vec<_> = (0..50)
            .map(|n| format!("https://example.org/{n}"))
            .collect();
        assert_eq!(links(&text.join("\n")).len(), MOST);
        assert_eq!(links("https://a.example https://a.example").len(), 1);
        let long = format!("https://example.org/{}", "a".repeat(LONGEST));
        assert_eq!(links(&long), []);
    }
}
