//! Who a device is: the SHA-256 of its certificate. A name or an address can be
//! taken by anyone on the network, this cannot.

use serde::{Deserialize, Serialize};
use std::fmt;

/// 64 hexadecimal digits, in capitals as LocalSend writes them.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Fingerprint(String);

impl Fingerprint {
    /// `None` for anything that is not a SHA-256.
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| Self(text.to_ascii_uppercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The four signs shown beside a name. Enough to tell two phones apart, not
    /// to prove which is which: a certificate with the same four can be made in
    /// minutes.
    pub fn code(&self) -> &str {
        &self.0[..4]
    }

    /// The whole of it in groups of four, to compare with another screen.
    pub fn groups(&self) -> String {
        let groups: Vec<&str> = (0..64).step_by(4).map(|at| &self.0[at..at + 4]).collect();
        groups.join(" ")
    }
}

impl TryFrom<String> for Fingerprint {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or("not a fingerprint")
    }
}

impl From<Fingerprint> for String {
    fn from(fingerprint: Fingerprint) -> Self {
        fingerprint.0
    }
}

/// The code alone, for the log: the whole would name the device for good.
impl fmt::Debug for Fingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sha256_is_a_fingerprint() {
        let text = "a3f9".repeat(16);
        let fingerprint = Fingerprint::parse(&text).unwrap();
        assert_eq!(fingerprint.as_str(), text.to_uppercase());
        assert_eq!(fingerprint.code(), "A3F9");
        assert_eq!(fingerprint.groups(), vec!["A3F9"; 16].join(" "));
        assert_eq!(format!("{fingerprint:?}"), "A3F9");

        for wrong in [
            "",
            "random string",
            &text[1..],
            &"é".repeat(32),
            &"g".repeat(64),
        ] {
            assert_eq!(Fingerprint::parse(wrong), None, "{wrong}");
        }
    }
}
