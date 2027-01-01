pub mod api;
mod convert;
mod frb_generated;

#[cfg(test)]
mod tests {
    use crate::convert::post;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn a_callback_that_does_not_finish_holds_up_no_other() {
        let (tx, rx) = channel();
        let started = tx.clone();
        post(Box::pin(async move {
            started.send(0).unwrap();
            std::future::pending::<()>().await
        }));
        for n in 1..=100 {
            let tx = tx.clone();
            post(Box::pin(async move { tx.send(n).unwrap() }));
        }
        let heard: Vec<i32> = (0..=100).map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(heard, (0..=100).collect::<Vec<_>>(), "called in the order they were made");
    }
}
