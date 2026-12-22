//! Ending a transfer from anywhere, once, with the reason.

use super::failure::Failure;
use std::sync::{Arc, OnceLock};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Default)]
pub struct Stop {
    token: CancellationToken,
    why: Arc<OnceLock<Failure>>,
}

impl Stop {
    /// Ends the transfer. The first reason is the one that counts.
    pub fn now(&self, why: Failure) {
        let _ = self.why.set(why);
        self.token.cancel();
    }

    pub fn why(&self) -> Option<Failure> {
        self.why.get().cloned()
    }

    /// Waits for the end.
    pub async fn stopped(&self) -> Failure {
        self.token.cancelled().await;
        self.why().unwrap_or(Failure::Cancelled)
    }

    /// For the calls of the core that can be interrupted.
    pub fn token(&self) -> CancellationToken {
        self.token.clone()
    }
}
