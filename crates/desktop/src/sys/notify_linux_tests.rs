use super::*;

#[test]
fn a_name_is_no_markup() {
    assert_eq!(plain("<b>a&b</b>"), "&lt;b&gt;a&amp;b&lt;/b&gt;");
}
