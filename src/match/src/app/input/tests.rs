use super::{FingerPhase, Input, InputEvent, InputQueue};
use glam::Vec2;
use serde_json::from_str;

fn deliver(input: &mut Input, json: &str) {
    let queue = InputQueue::default();
    for message in from_str::<Vec<InputEvent>>(json).unwrap() {
        queue.push(message);
    }
    input.drain(&queue);
}

#[test]
fn the_cursor_and_both_edges_of_a_click_reach_one_frame_in_order() {
    let raw = r#"[
        {"type":"cursor","x":11,"y":12},
        {"type":"button","button":0,"pressed":true},
        {"type":"cursor","x":14,"y":16},
        {"type":"button","button":0,"pressed":false},
        {"type":"wheel","pixels":true,"x":1,"y":-5},
        {"type":"wheel","pixels":false,"x":2,"y":3}
    ]"#;
    let mut input = Input::default();
    deliver(&mut input, raw);
    assert_eq!(input.events, from_str::<Vec<InputEvent>>(raw).unwrap());
    assert!(input.buttons.is_empty());
    assert_eq!(input.cursor, Some(Vec2::new(14., 16.)));
    deliver(&mut input, "[]");
    assert!(input.events.is_empty());
    assert!(input.cursor.is_some());
}

#[test]
fn a_key_has_one_press_until_released() {
    let mut input = Input::default();
    deliver(
        &mut input,
        r#"[
        {"type":"key","code":"Space","pressed":true,"repeat":false},
        {"type":"key","code":"Space","pressed":true,"repeat":true},
        {"type":"key","code":"Space","pressed":true,"repeat":false}
    ]"#,
    );
    assert_eq!(input.events.len(), 1);
    deliver(&mut input, "[]");
    assert!(input.keys.contains("Space"));
    deliver(
        &mut input,
        r#"[{"type":"key","code":"Space","pressed":false,"repeat":false}]"#,
    );
    assert!(input.keys.is_empty());
    assert_eq!(input.events.len(), 1);
}

#[test]
fn cancellation_only_ends_its_finger_and_focus_loss_clears_all_holds() {
    let mut input = Input::default();
    deliver(
        &mut input,
        r#"[
        {"type":"focus","focused":true},
        {"type":"key","code":"KeyW","pressed":true,"repeat":false},
        {"type":"button","button":2,"pressed":true},
        {"type":"cursor","x":3,"y":4},
        {"type":"touch","id":13,"x":4,"y":5,"phase":"started"},
        {"type":"touch","id":91,"x":6,"y":7,"phase":"started"},
        {"type":"touch","id":13,"x":4,"y":5,"phase":"canceled"},
        {"type":"touch","id":13,"x":9,"y":2,"phase":"moved"}
    ]"#,
    );
    assert_eq!(input.fingers.len(), 1);
    assert_eq!(input.fingers[&91], Vec2::new(6., 7.));
    assert!(matches!(
        input.events.last(),
        Some(InputEvent::Touch {
            phase: FingerPhase::Canceled,
            ..
        })
    ));
    assert!(input.focused);
    deliver(&mut input, r#"[{"type":"focus","focused":false}]"#);
    assert!(input.buttons.is_empty() && input.keys.is_empty() && input.fingers.is_empty());
    assert!(!input.focused && input.cursor.is_none());
}

#[test]
fn scale_changes_resize_the_surface_and_leave_css_coordinates_alone() {
    let mut input = Input::default();
    deliver(
        &mut input,
        r#"[
        {"type":"resize","width":1200,"height":600,"scale":1.5},
        {"type":"cursor","x":4.5,"y":5.5},
        {"type":"resize","width":1600,"height":800,"scale":2}
    ]"#,
    );
    assert_eq!(input.size, Some((1600, 800, 2.)));
    assert_eq!(input.cursor, Some(Vec2::new(4.5, 5.5)));
    deliver(
        &mut input,
        r#"[{"type":"resize","width":0,"height":0,"scale":0}]"#,
    );
    assert_eq!(input.size, Some((1600, 800, 2.)));
}
