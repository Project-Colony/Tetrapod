//! The certificate of this computer, which is who it is for every other device.
//! It is made once and never replaced without the user's word: each device that
//! trusts this computer would have to trust it again.

use super::failure::Failure;
use super::files;
use super::fingerprint::Fingerprint;
use localsend::crypto::cert;
use localsend::http::client::{ClientError, LsHttpClientV2};
use localsend::http::server::TlsConfig;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;
use std::time::Duration;

pub struct Identity {
    pub fingerprint: Fingerprint,
    certificate: String,
    private_key: String,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    certificate: String,
    private_key: String,
}

impl Identity {
    /// The identity kept at `path`, made on the first launch.
    pub fn open(path: &Path) -> Result<Self, Failure> {
        match files::load::<Stored>(path) {
            Ok(None) => Self::create(path),
            Ok(Some(stored)) => {
                keep_private(path).map_err(|error| Failure::storage(path, &error))?;
                Self::read(stored).ok_or_else(|| Failure::IdentityDamaged { path: path.into() })
            }
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                Err(Failure::storage(path, &error))
            }
            Err(_) => Err(Failure::IdentityDamaged { path: path.into() }),
        }
    }

    /// Makes a new identity in the place of a damaged one, which is kept beside
    /// it.
    pub fn renew(path: &Path) -> Result<Self, Failure> {
        if path.exists() {
            files::set_aside(path, "damaged").map_err(|error| Failure::storage(path, &error))?;
        }
        Self::create(path)
    }

    fn create(path: &Path) -> Result<Self, Failure> {
        let storage = |detail: String| Failure::Storage {
            path: path.into(),
            detail,
        };
        let made = cert::generate_self_signed().map_err(|error| storage(error.to_string()))?;
        let stored = Stored {
            certificate: made.certificate_pem,
            private_key: made.private_key_pem,
        };
        files::save(path, &stored).map_err(|error| storage(error.to_string()))?;
        Self::read(stored).ok_or_else(|| storage("unusable certificate".to_string()))
    }

    /// `None` when the two do not belong together or are not what they should
    /// be.
    fn read(stored: Stored) -> Option<Self> {
        let block = pem::parse(&stored.certificate).ok()?;
        let identity = Self {
            fingerprint: Fingerprint::parse(&cert::fingerprint_from_cert_der(block.contents()))?,
            certificate: stored.certificate,
            private_key: stored.private_key,
        };
        cert::verify_cert_from_der(block.contents(), None).ok()?;
        // Building a client compares the key with the certificate.
        identity.client(None, None).ok()?;
        Some(identity)
    }

    /// A client that shows this identity. With `expected`, it says nothing to a
    /// device that has another certificate.
    pub fn client(
        &self,
        expected: Option<&Fingerprint>,
        timeout: Option<Duration>,
    ) -> Result<LsHttpClientV2, ClientError> {
        LsHttpClientV2::try_new(
            &self.private_key,
            &self.certificate,
            expected.map(|fingerprint| fingerprint.as_str().to_string()),
            timeout,
        )
    }

    pub fn for_server(&self) -> TlsConfig {
        TlsConfig {
            cert: self.certificate.clone(),
            private_key: self.private_key.clone(),
        }
    }

    pub fn for_discovery(&self) -> localsend::discovery::DeviceIdentity {
        localsend::discovery::DeviceIdentity {
            cert_pem: self.certificate.clone(),
            private_key_pem: self.private_key.clone(),
        }
    }
}

/// A backup or a copy may have opened the file to other users.
#[cfg(unix)]
fn keep_private(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn keep_private(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_identity_stays_the_same_and_private() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("identity.json");
        let first = Identity::open(&path).unwrap().fingerprint;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = || fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(), 0o600);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(Identity::open(&path).unwrap().fingerprint, first);
            assert_eq!(mode(), 0o600);
        }
        assert_eq!(Identity::open(&path).unwrap().fingerprint, first);
    }

    #[test]
    fn a_damaged_identity_is_never_replaced_in_silence() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("identity.json");
        let first = Identity::open(&path).unwrap().fingerprint;
        let whole = fs::read_to_string(&path).unwrap();

        let other = folder.path().join("other.json");
        Identity::open(&other).unwrap();
        let other: Stored = files::load(&other).unwrap().unwrap();
        let mut mixed: Stored = serde_json::from_str(&whole).unwrap();
        mixed.private_key = other.private_key;

        for damaged in [
            String::new(),
            whole[..whole.len() / 2].to_string(),
            whole.replace("BEGIN", "BEGUN"),
            serde_json::to_string(&mixed).unwrap(),
        ] {
            fs::write(&path, &damaged).unwrap();
            assert_eq!(
                Identity::open(&path).err(),
                Some(Failure::IdentityDamaged { path: path.clone() })
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), damaged, "left alone");
        }

        let renewed = Identity::renew(&path).unwrap().fingerprint;
        assert_ne!(renewed, first);
        assert_eq!(Identity::open(&path).unwrap().fingerprint, renewed);
        assert!(folder.path().join("identity.damaged").exists());
    }
}
