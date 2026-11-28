// Surface::set_scrollback changes the primary screen's scrollback limit at
// runtime; dropped rows count as evicted, also with the alternate screen up.
#![cfg(not(feature = "pty"))]
use librio::{Engine, Surface, SurfaceDelegate, SurfaceDesc, SurfaceId};
use std::sync::Arc;

struct Quiet;
impl SurfaceDelegate for Quiet {
    fn wakeup(&self, _: SurfaceId) {}
}

fn surface() -> Surface {
    let desc = SurfaceDesc {
        cols: 10,
        rows: 3,
        scrollback: 100,
        ..SurfaceDesc::default()
    };
    Engine::new(Arc::new(Quiet)).create_surface(&desc).unwrap()
}

fn fill(s: &Surface, n: usize) {
    for i in 0..n {
        s.inject_output(format!("r{i}\r\n").as_bytes());
    }
}

#[test]
fn a_smaller_limit_drops_the_oldest_rows_and_a_larger_one_lets_them_grow() {
    let s = surface();
    fill(&s, 50);
    assert_eq!(s.history_size(), 48);
    s.set_scrollback(10);
    assert_eq!(s.history_size(), 10);
    assert!(s.dump().starts_with("r38"), "{}", s.dump());
    s.set_scrollback(1000);
    fill(&s, 200);
    assert_eq!(s.history_size(), 210);
}

#[test]
fn the_limit_applies_to_the_primary_screen_with_the_alternate_one_up() {
    let s = surface();
    fill(&s, 50);
    s.inject_output(b"\x1b[?1049h");
    assert_eq!(s.history_size(), 0, "alternate screen has none");
    s.set_scrollback(5);
    s.inject_output(b"\x1b[?1049l");
    assert_eq!(s.history_size(), 5);
}
