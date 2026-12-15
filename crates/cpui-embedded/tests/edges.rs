use cpui_embedded::IRect;

#[test]
fn damage_at_edges() {
    let one = IRect {
        x0: -2,
        x1: -1,
        y0: 0,
        y1: 1,
    };
    assert_eq!(one.bar_damage(0, u32::MAX), Some(one));
    assert_eq!(one.bar_damage(1, 0), Some(one));
    assert_eq!(IRect { x1: -2, ..one }.bar_damage(0, 1), None);
    assert_eq!(IRect { y1: 0, ..one }.bar_damage(0, 1), None);
}
