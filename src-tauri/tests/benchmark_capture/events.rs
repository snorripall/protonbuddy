use super::fixture::*;
use std::{sync::mpsc::Receiver, time::Duration};
pub fn event(events: &Receiver<CaptureEvent>) -> CaptureEvent {
    events.recv_timeout(Duration::from_secs(30)).unwrap()
}
pub fn configured(events: &Receiver<CaptureEvent>) {
    assert!(matches!(event(events), CaptureEvent::Configured));
    println!("T14_EVENT Configured");
}
pub fn created(events: &Receiver<CaptureEvent>) -> BenchmarkContext {
    match event(events) {
        CaptureEvent::Created { filename, context } => {
            assert_eq!(filename, "game.csv");
            println!(
                "T14_EVENT Created {}",
                serde_json::to_string(&context).unwrap()
            );
            *context
        }
        other => panic!("expected exact CREATE, got {other:?}"),
    }
}
pub fn closed(events: &Receiver<CaptureEvent>) {
    match event(events) {
        CaptureEvent::ClosedWrite { filename } => assert_eq!(filename, "game.csv"),
        other => panic!("expected exact CLOSE_WRITE, got {other:?}"),
    }
    println!("T14_EVENT ClosedWrite");
}
pub fn finished(events: &Receiver<CaptureEvent>, state: CaptureState) {
    match event(events) {
        CaptureEvent::Finished(outcome) => {
            assert_eq!(outcome.state, state);
            println!(
                "T14_EVENT Finished {}",
                serde_json::to_string(&outcome).unwrap()
            );
        }
        other => panic!("expected terminal state, got {other:?}"),
    }
}
