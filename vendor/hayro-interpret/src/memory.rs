//! Brother Pdfly patch: one allowance for the memory decoding images takes, across all the threads of the
//! program (#7790). Each image had limits of its own, so a few pages drawn at once could each ask for
//! gigabytes, and an allocation that fails ends the program.

use std::cell::Cell;
use std::sync::{Condvar, Mutex, PoisonError};

/// The bytes images being decoded may hold together: enough for the largest single image drawn (2^28
/// pixels of 16-bit colour).
#[cfg(target_pointer_width = "64")]
const ALLOWANCE: u64 = 3 << 30;
#[cfg(not(target_pointer_width = "64"))]
const ALLOWANCE: u64 = 1 << 30;

static HELD: Mutex<u64> = Mutex::new(0);
static RELEASED: Condvar = Condvar::new();

std::thread_local! {
    /// What this thread's own decodes hold: an image and, inside it, its mask.
    static OWN: Cell<u64> = const { Cell::new(0) };
}

/// A decode's share, given back when dropped.
pub(crate) struct Held(u64);

impl Drop for Held {
    fn drop(&mut self) {
        OWN.with(|own| own.set(own.get().saturating_sub(self.0)));
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        *held = held.saturating_sub(self.0);
        RELEASED.notify_all();
    }
}

/// The bytes decoding an image of this size takes: its samples and the RGB and alpha made of them.
pub(crate) fn image_bytes(width: u32, height: u32, components: u8, bits: u8) -> u64 {
    let samples = u64::from(components.max(1)) * if bits > 8 { 2 } else { 1 };
    u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(samples + 4)
}

/// Hold `bytes` while an image decodes. Waits while the images of other threads take the room. `None` for
/// more than the whole allowance: the image is left out.
pub(crate) fn hold(bytes: u64) -> Option<Held> {
    if bytes > ALLOWANCE {
        return None;
    }
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    // A thread that holds some already, a mask inside its image, never waits: two of them could wait for
    // each other.
    while OWN.with(Cell::get) == 0 && held.saturating_add(bytes) > ALLOWANCE {
        held = RELEASED.wait(held).unwrap_or_else(PoisonError::into_inner);
    }
    *held = held.saturating_add(bytes);
    OWN.with(|own| own.set(own.get().saturating_add(bytes)));
    Some(Held(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_wait_for_room_and_masks_do_not() {
        assert!(hold(ALLOWANCE + 1).is_none());
        let image = hold(ALLOWANCE - 10).unwrap();
        let mask = hold(100).unwrap();
        let other = std::thread::spawn(|| drop(hold(100).unwrap()));
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!other.is_finished(), "another thread waits");
        drop(mask);
        drop(image);
        other.join().unwrap();
        assert_eq!(*HELD.lock().unwrap(), 0);
    }
}
