use std::time::Duration;

pub const MIN_CYCLE_US: u32 = 100;
pub const MAX_CYCLE_US: u32 = 100_000;

pub fn receive<T>(
    rx: &std::sync::mpsc::Receiver<T>,
    wait: Duration,
    waiter: &crate::transport::duration::DeadlineWaiter,
) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
    if wait >= Duration::from_millis(1) {
        return rx.recv_timeout(wait);
    }
    match rx.try_recv() {
        Ok(command) => return Ok(command),
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            return Err(std::sync::mpsc::RecvTimeoutError::Disconnected);
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => {}
    }
    waiter.wait(wait);
    rx.try_recv().map_err(|error| match error {
        std::sync::mpsc::TryRecvError::Empty => std::sync::mpsc::RecvTimeoutError::Timeout,
        std::sync::mpsc::TryRecvError::Disconnected => {
            std::sync::mpsc::RecvTimeoutError::Disconnected
        }
    })
}
