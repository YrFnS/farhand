use farhand_proto::Codec;

use crate::order::Order;

/// Writes the numbers that H.264 headers are made of.
#[derive(Default)]
struct Bits(Vec<bool>);

impl Bits {
    fn put(mut self, count: u32, value: u32) -> Self {
        self.0.extend((0..count).rev().map(|i| value >> i & 1 == 1));
        self
    }

    fn number(self, value: u32) -> Self {
        let length = (value + 1).ilog2();
        self.put(length, 0).put(length + 1, value + 1)
    }

    /// A unit with its start code, padded as the standard says.
    fn unit(self, head: u8) -> Vec<u8> {
        let mut bytes = vec![0, 0, 0, 1, head];
        let mut bits = self.put(1, 1).0;
        bits.resize(bits.len().next_multiple_of(8), false);
        let mut zeros = 0;
        for byte in bits.chunks(8) {
            let byte = byte.iter().fold(0, |sum, &bit| sum << 1 | u8::from(bit));
            if zeros >= 2 && byte <= 3 {
                bytes.push(3);
                zeros = 0;
            }
            zeros = if byte == 0 { zeros + 1 } else { 0 };
            bytes.push(byte);
        }
        bytes
    }
}

/// A key picture with a parameter set of the High profile that spells out a
/// scaling list and counts pictures in 4 bits.
fn key(gaps_allowed: bool) -> Vec<u8> {
    let mut set = Bits::default().put(8, 100).put(16, 0x0028).number(0);
    set = set.number(1).number(0).number(0).put(1, 0).put(1, 1);
    // One list of 16 steps of nothing, one that ends at once, six unsaid.
    set = (0..16).fold(set.put(1, 1), |set, _| set.number(0));
    set = set.put(1, 1).number(16).put(6, 0);
    set = set.number(0).number(0).number(4).number(1);
    let set = set.put(1, gaps_allowed.into()).unit(0x67);
    [
        set,
        Bits::default()
            .number(0)
            .number(7)
            .number(0)
            .put(4, 0)
            .unit(0x65),
    ]
    .concat()
}

fn picture(number: u32, referred_to: bool) -> Vec<u8> {
    let head = if referred_to { 0x61 } else { 0x01 };
    Bits::default()
        .number(0)
        .number(5)
        .number(0)
        .put(4, number)
        .unit(head)
}

#[test]
fn a_gap_is_noticed_and_a_wrap_isnt_one() {
    let mut order = Order::new(Codec::H264);
    assert!(order.follows(&key(false)));
    for number in 1..40 {
        assert!(order.follows(&picture(number % 16, true)), "{number}");
    }
    assert!(!order.follows(&picture(9, true)));
    assert!(order.follows(&key(false)));
    assert!(order.follows(&picture(1, true)));
    assert!(!order.follows(&picture(3, true)));
}

#[test]
fn a_picture_nobody_refers_to_leaves_no_gap() {
    let mut order = Order::new(Codec::H264);
    assert!(order.follows(&key(false)));
    assert!(order.follows(&picture(1, true)));
    assert!(order.follows(&picture(2, false)));
    assert!(order.follows(&picture(2, true)));
    assert!(order.follows(&picture(3, true)));
}

#[test]
fn what_cant_be_told_passes() {
    let mut order = Order::new(Codec::H264);
    assert!(order.follows(&picture(9, true)), "no parameters yet");
    assert!(order.follows(&key(true)));
    assert!(order.follows(&picture(9, true)), "the stream allows gaps");
    for cut in 0..40 {
        let key = key(false);
        order.follows(&key[..cut.min(key.len())]);
    }
    assert!(Order::new(Codec::Hevc).follows(&picture(9, true)));
}
