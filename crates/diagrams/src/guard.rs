//! Drawing goes on in a thread of its own: a panic, a deep recursion or an endless layout there costs one diagram, not
//! the program.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::Duration,
};

use crate::{Drawing, Mistake};

/// Only address space: Windows gives the memory when it is touched.
const STACK: usize = 256 << 20;
const PATIENCE: Duration = Duration::from_secs(5);
/// So many threads may be stuck at once before nothing new is begun.
const STUCK: isize = 3;

/// Threads nobody waits for any more that are still at work.
static LOST: AtomicIsize = AtomicIsize::new(0);

pub fn run(work: impl FnOnce() -> Result<Drawing, Mistake> + Send + 'static) -> Result<Drawing, Mistake> {
    within(PATIENCE, work)
}

fn within(
    patience: Duration,
    work: impl FnOnce() -> Result<Drawing, Mistake> + Send + 'static,
) -> Result<Drawing, Mistake> {
    if LOST.load(Ordering::Relaxed) >= STUCK {
        return Err(Mistake::new("other diagrams are still being drawn"));
    }
    let (tell, told) = channel();
    // Whoever sets it second knows that the other one is through.
    let over = Arc::new(AtomicBool::new(false));
    let ours = over.clone();
    let thread = thread::Builder::new().name("diagram".into()).stack_size(STACK).spawn(move || {
        let _ = tell.send(catch_unwind(AssertUnwindSafe(work)));
        if ours.swap(true, Ordering::AcqRel) {
            LOST.fetch_sub(1, Ordering::Relaxed);
        }
    });
    if thread.is_err() {
        return Err(Mistake::new("no room for another thread"));
    }
    let done = match told.recv_timeout(patience) {
        Err(RecvTimeoutError::Timeout) if !over.swap(true, Ordering::AcqRel) => {
            LOST.fetch_add(1, Ordering::Relaxed);
            return Err(Mistake::new("this diagram takes too long to draw"));
        }
        Err(RecvTimeoutError::Timeout) => told.recv().ok(),
        done => done.ok(),
    };
    match done {
        Some(Ok(drawn)) => drawn,
        _ => Err(Mistake::new("this diagram cannot be drawn")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_a_mistake() {
        assert!(run(|| panic!("on purpose")).is_err());
    }

    #[test]
    fn nobody_waits_for_ever() {
        let slow = within(Duration::from_millis(20), || {
            thread::sleep(Duration::from_millis(200));
            Err(Mistake::new("late"))
        });
        assert!(slow.unwrap_err().text.contains("too long"));
    }
}
