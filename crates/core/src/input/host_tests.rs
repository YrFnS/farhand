use super::*;

/// Nobody makes room after the end, so whoever still reads events from the
/// network mustn't wait for it.
#[tokio::test]
async fn nobody_waits_for_room_after_the_end() {
    let desk = InputDesk::new();
    desk.close();
    let much = async {
        for n in 0..CROWDED * 2 {
            let text = InputEvent::Text(n.to_string());
            desk.push(text).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), much)
        .await
        .unwrap();
}
