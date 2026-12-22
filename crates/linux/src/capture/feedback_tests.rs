use super::*;

const XR24: u32 = 0x3432_5258;
const AR24: u32 = 0x3432_5241;

fn table(rows: &[(u32, u64)]) -> Vec<u8> {
    rows.iter()
        .flat_map(|(format, modifier)| {
            let mut row = format.to_ne_bytes().to_vec();
            row.extend([0xAA; 4]);
            row.extend(modifier.to_ne_bytes());
            row
        })
        .collect()
}

#[test]
fn rows_are_read_by_number_and_missing_ones_skipped() {
    let hearing = Hearing {
        table: table(&[(XR24, 7), (AR24, 8), (XR24, u64::MAX)]),
        ..Hearing::default()
    };
    let numbers: Vec<u8> = [2_u16, 0, 900]
        .iter()
        .flat_map(|n| n.to_ne_bytes())
        .collect();
    assert_eq!(hearing.rows(&numbers), [(XR24, u64::MAX), (XR24, 7)]);
}

#[test]
fn only_the_cards_own_pairs_count() {
    let mut hearing = Hearing {
        main: Some(5),
        groups: vec![
            (Some(9), vec![(XR24, 1)]),
            (Some(5), vec![(XR24, 2), (AR24, 3)]),
            (Some(5), vec![(XR24, 4)]),
        ],
        ..Hearing::default()
    };
    let feedback = hearing.finish().unwrap();
    assert_eq!(feedback.device, 5);
    assert_eq!(feedback.modifiers(XR24).collect::<Vec<_>>(), [2, 4]);
    assert!(feedback.lists(AR24, 3) && !feedback.lists(AR24, 2) && !feedback.lists(XR24, 1));
}
