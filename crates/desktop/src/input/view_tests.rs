use super::*;

fn view(window: (f32, f32), picture: (f32, f32)) -> View {
    View {
        window,
        picture,
        ..View::new()
    }
}

fn close(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.002 && (a.1 - b.1).abs() < 0.002
}

#[test]
fn the_whole_picture_is_shown_with_bars() {
    let wide = view((1920.0, 1200.0), (2560.0, 1440.0)).drawn();
    assert_eq!(
        (wide.x, wide.y, wide.w, wide.h),
        (0.0, 60.0, 1920.0, 1080.0)
    );
    let phone = view((1920.0, 1080.0), (1080.0, 2340.0)).drawn();
    assert_eq!((phone.h, phone.y), (1080.0, 0.0));
    assert!(phone.w < 500.0 && phone.x > 700.0);
}

#[test]
fn corners_reach_corners() {
    let mut view = view((1920.0, 1200.0), (2560.0, 1440.0));
    assert_eq!(view.point(0.0, 60.0), ((0.0, 0.0), true));
    assert_eq!(view.point(1920.0, 1140.0), ((1.0, 1.0), true));
    assert_eq!(view.point(960.0, 600.0), ((0.5, 0.5), true));
}

#[test]
fn a_point_on_a_bar_is_the_nearest_edge_and_not_inside() {
    let mut view = view((1920.0, 1200.0), (2560.0, 1440.0));
    assert_eq!(view.point(480.0, 10.0), ((0.25, 0.0), false));
    assert_eq!(view.point(-5.0, 600.0), ((0.0, 0.5), false));
}

#[test]
fn zoom_keeps_every_place_in_reach() {
    let mut view = view((1000.0, 1000.0), (1000.0, 500.0));
    view.zoom_by(8.0);
    assert!(view.zoom() > 4.0);
    // Both ways are now larger than the window: its corners are the
    // picture's corners.
    assert!(close(view.point(0.0, 0.0).0, (0.0, 0.0)));
    assert!(close(view.point(1000.0, 1000.0).0, (1.0, 1.0)));
    assert!(close(view.point(250.0, 700.0).0, (0.25, 0.7)));
    // What is drawn under the pointer is the place that is sent.
    let drawn = view.drawn();
    assert!((drawn.x + 0.25 * drawn.w - 250.0).abs() < 1.0);
    assert!((drawn.y + 0.7 * drawn.h - 700.0).abs() < 1.0);
}

#[test]
fn zoom_stays_in_its_limits() {
    let mut view = view((100.0, 100.0), (100.0, 100.0));
    view.zoom_by(100.0);
    assert_eq!(view.zoom(), MOST_ZOOM);
    view.zoom_by(-100.0);
    assert_eq!(view.zoom(), 1.0);
}
