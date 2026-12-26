use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::thread;

pub fn compile<T: Sync, R: Send>(
    units: &[T],
    compile: impl Fn(&T) -> Result<R, String> + Sync,
    mut progress: impl FnMut(usize),
) -> Result<Vec<R>, String> {
    let limit = thread::available_parallelism()
        .map_or(4, usize::from)
        .min(32);
    schedule(units, limit, compile, &mut progress)
}

fn schedule<T: Sync, R: Send>(
    units: &[T],
    limit: usize,
    compile: impl Fn(&T) -> Result<R, String> + Sync,
    progress: &mut impl FnMut(usize),
) -> Result<Vec<R>, String> {
    let jobs = limit.max(1).min(units.len());
    let next = AtomicUsize::new(0);
    let mut results: Vec<Option<Result<R, String>>> =
        std::iter::repeat_with(|| None).take(units.len()).collect();
    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let mut workers = Vec::with_capacity(jobs);
        for _ in 0..jobs {
            let tx = tx.clone();
            let compile = &compile;
            let next = &next;
            workers.push(scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(unit) = units.get(i) else {
                        break;
                    };
                    let value = compile(unit);
                    if value.is_err() {
                        next.store(units.len(), Ordering::Relaxed);
                    }
                    if tx.send((i, value)).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(tx);
        for (n, (i, result)) in rx.into_iter().enumerate() {
            results[i] = Some(result);
            let count = n + 1;
            if count.is_multiple_of(jobs) || count == units.len() {
                progress(count);
            }
        }
        let mut failed = false;
        for worker in workers {
            failed |= worker.join().is_err();
        }
        if failed {
            return Err("编译线程异常退出".to_owned());
        }
        results
            .into_iter()
            .map(|v| v.unwrap_or_else(|| Err("编译未完成".into())))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_workers_preserve_link_order_and_progress() {
        let input: Vec<_> = (0..57).collect();
        let mut events = Vec::new();
        let out = schedule(&input, 3, |&n| Ok((n, thread::current().id())), &mut |n| {
            events.push(n)
        })
        .unwrap();
        assert_eq!(events.last(), Some(&57));
        assert_eq!(out.iter().map(|v| v.0).collect::<Vec<_>>(), input);
        assert!(
            out.iter()
                .map(|v| v.1)
                .collect::<std::collections::HashSet<_>>()
                .len()
                <= 3
        );
    }

    #[test]
    fn failed_job_cancels_queued_work_and_preserves_the_diagnostic() {
        let calls = AtomicUsize::new(0);
        let err = schedule(
            &[0, 1, 2, 3],
            1,
            |&n| {
                calls.fetch_add(1, Ordering::Relaxed);
                if n == 1 {
                    Err("bad unit".into())
                } else {
                    Ok(n)
                }
            },
            &mut |_| {},
        )
        .unwrap_err();
        assert_eq!(err, "bad unit");
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert!(
            schedule::<i32, i32>(&[], 3, |_| unreachable!(), &mut |_| panic!())
                .unwrap()
                .is_empty()
        );
    }
}
