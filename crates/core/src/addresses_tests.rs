use super::*;

fn sorted(texts: &[&str]) -> Vec<String> {
    best(texts.iter().map(|text| text.parse().unwrap()))
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn home_first_then_the_vpn() {
    let addresses = sorted(&[
        "172.17.0.1:1",
        "[fd7a::1]:1",
        "100.101.102.103:1",
        "192.168.1.5:1",
        "192.168.1.5:1",
        "127.0.0.1:1",
        "[fe80::1]:1",
        "0.0.0.0:1",
        "[2001:db8::1]:1",
    ]);
    let expected = [
        "192.168.1.5:1",
        "100.101.102.103:1",
        "172.17.0.1:1",
        "[2001:db8::1]:1",
        "[fd7a::1]:1",
    ];
    assert_eq!(addresses, expected);
}

#[test]
fn loopback_only_when_alone_and_never_too_many() {
    assert_eq!(sorted(&["127.0.0.1:5", "[::1]:5"]).len(), 2);
    let many: Vec<String> = (1..30).map(|i| format!("10.0.0.{i}:1")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(sorted(&many).len(), MOST);
}
