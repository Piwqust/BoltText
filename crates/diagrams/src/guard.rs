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
    time::{Duration, Instant},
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
    // The heavy ones come to an end some time: whoever comes after them waits for that, not for ever.
    let start = Instant::now();
    while LOST.load(Ordering::Relaxed) >= STUCK {
        if start.elapsed() >= patience {
            return Err(Mistake::new("other diagrams are still being drawn", "ещё рисуются другие схемы"));
        }
        thread::sleep(Duration::from_millis(15));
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
        return Err(Mistake::new("no room for another thread", "системе не хватает памяти"));
    }
    let done = match told.recv_timeout(patience) {
        Err(RecvTimeoutError::Timeout) if !over.swap(true, Ordering::AcqRel) => {
            LOST.fetch_add(1, Ordering::Relaxed);
            return Err(Mistake::new("this diagram takes too long to draw", "эта схема рисуется слишком долго"));
        }
        Err(RecvTimeoutError::Timeout) => told.recv().ok(),
        done => done.ok(),
    };
    match done {
        Some(Ok(drawn)) => drawn,
        _ => Err(Mistake::failed()),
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
            Err(Mistake::new("late", "поздно"))
        });
        assert!(slow.unwrap_err().text.contains("too long"));
    }

    #[test]
    fn those_that_come_after_heavy_ones_wait_for_them() {
        for _ in 0..STUCK {
            let slow = within(Duration::from_millis(1), || {
                thread::sleep(Duration::from_millis(400));
                Err(Mistake::empty())
            });
            assert!(slow.is_err());
        }
        // Drawn all the same, a little later.
        let light = within(Duration::from_secs(5), || Ok(Drawing { svg: "x".into(), width: 1.0, height: 1.0 }));
        assert_eq!(light.unwrap().svg, "x");
    }
}
