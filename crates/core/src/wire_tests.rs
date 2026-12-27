use super::*;

#[test]
fn close_codes_are_the_wire() {
    let pinned = [
        (1, Close::End(EndReason::Closed)),
        (2, Close::End(EndReason::Stopped)),
        (3, Close::End(EndReason::NotAllowed)),
        (4, Close::End(EndReason::Unpaired)),
        (5, Close::End(EndReason::Version)),
        (6, Close::End(EndReason::Failed)),
        (20, Close::NotPairing),
        (21, Close::WrongCode),
        (22, Close::Busy),
        (23, Close::Paired),
        (24, Close::Heard),
    ];
    for (code, close) in pinned {
        assert_eq!(close.code(), code);
        assert_eq!(Close::from_code(code.into()), Some(close));
    }
    assert_eq!(Close::from_code(0), None);
}

#[test]
fn priorities_follow_the_order_of_importance() {
    let kinds = [
        StreamKind::Input,
        StreamKind::Audio,
        StreamKind::Video,
        StreamKind::Clipboard,
        StreamKind::CopiedFiles,
        StreamKind::Folder,
        StreamKind::File,
    ];
    assert!(kinds.is_sorted_by(|a, b| priority(*a) > priority(*b)));
    assert!(priority(StreamKind::Input) > CONTROL_PRIORITY);
    assert!(CONTROL_PRIORITY > priority(StreamKind::Audio));
}

#[tokio::test]
async fn messages_match_the_blocking_ones_and_are_limited() {
    let mut bytes = Vec::new();
    write_message(&mut bytes, &StreamKind::Video).await.unwrap();
    assert_eq!(bytes, frame(&StreamKind::Video).unwrap());
    let back: StreamKind = read_message(&mut &bytes[..]).await.unwrap();
    assert_eq!(back, StreamKind::Video);

    let huge = (u32::MAX).to_le_bytes();
    let error = read_message::<_, StreamKind>(&mut &huge[..]).await;
    assert!(matches!(error, Err(FrameError::TooLarge(_))));
}
