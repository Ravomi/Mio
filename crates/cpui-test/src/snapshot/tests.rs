use super::check;

#[test]
fn a_snapshot_is_compared_with_its_reference_and_recorded_on_request() {
    let dir = std::env::temp_dir().join(format!("cpui-test-{}", std::process::id()));
    let (reference, new, diff) = (
        dir.join("panel.png"),
        dir.join("panel.new.png"),
        dir.join("panel.diff.png"),
    );
    let white = [255; 2 * 2 * 4];
    let mut dotted = white;
    dotted[12..15].fill(0);

    // Without a reference it fails, and leaves what was drawn to look at.
    let problem = check(&reference, 2, 2, &white, false).unwrap_err();
    assert!(problem.contains("no reference image"), "{problem}");
    assert_eq!((reference.exists(), new.exists()), (false, true));

    check(&reference, 2, 2, &white, true).unwrap();
    assert_eq!((reference.exists(), new.exists()), (true, false));
    check(&reference, 2, 2, &white, false).unwrap();

    let problem = check(&reference, 2, 2, &dotted, false).unwrap_err();
    let differs = "1 of 4 pixels differ, the first at (1, 1)";
    assert!(problem.contains(differs), "{problem}");
    assert_eq!((new.exists(), diff.exists()), (true, true));

    let problem = check(&reference, 1, 2, &white[..8], false).unwrap_err();
    let sizes = "1 × 2 pixels and the reference 2 × 2";
    assert!(problem.contains(sizes), "{problem}");
    assert_eq!((new.exists(), diff.exists()), (true, false));

    // Recording a change makes it the reference and clears what the failure left.
    check(&reference, 2, 2, &dotted, true).unwrap();
    check(&reference, 2, 2, &dotted, false).unwrap();
    assert_eq!((reference.exists(), new.exists()), (true, false));
    std::fs::remove_dir_all(&dir).unwrap();
}
