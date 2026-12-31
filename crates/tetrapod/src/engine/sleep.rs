//! Knowing that the computer slept: the sockets that were open before hear
//! nothing any more, and it may have woken up on another network.

use std::time::Duration;

/// More than two clocks can drift apart between two looks at them.
const GAP: Duration = Duration::from_secs(10);

/// Whether the computer slept while `steady` went by on a clock that stops
/// meanwhile, and `wall` on one that does not. This is enough where no service
/// tells.
pub fn slept(wall: Duration, steady: Duration) -> bool {
    wall > steady + GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_is_told_from_a_slow_moment() {
        let seconds = Duration::from_secs;
        assert!(slept(seconds(28_800), seconds(5)));
        assert!(!slept(seconds(6), seconds(5)));
        assert!(!slept(seconds(300), seconds(300)), "a busy computer");
        assert!(!slept(seconds(0), seconds(5)), "a clock set back");
    }
}
