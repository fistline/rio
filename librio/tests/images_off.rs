// Surface::set_images_enabled(false): a host that draws no images keeps no
// pixels and tells programs it has none.
#![cfg(not(feature = "pty"))]
use librio::{Engine, RenderState, SurfaceDelegate, SurfaceDesc, SurfaceId};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Replies(Mutex<Vec<u8>>);
impl SurfaceDelegate for Replies {
    fn wakeup(&self, _: SurfaceId) {}
    fn output(&self, _: SurfaceId, bytes: &[u8]) {
        self.0.lock().unwrap().extend_from_slice(bytes);
    }
}

fn sixel() -> Vec<u8> {
    let mut s = b"\x1bPq#0;2;100;0;0#0".to_vec();
    for _ in 0..4 {
        s.extend(std::iter::repeat_n(b'~', 40));
        s.push(b'-');
    }
    s.extend_from_slice(b"\x1b\\");
    s
}

fn kitty() -> Vec<u8> {
    // 2x2 RGBA, transmitted and displayed; base64 of 16 bytes of 0x7f.
    b"\x1b_Ga=T,f=32,s=2,v=2;f39/f39/f39/f39/f39/f39/f39/fw==\x1b\\".to_vec()
}

fn run(enabled: bool) -> (usize, usize, String) {
    let replies = Arc::new(Replies::default());
    let surface = Engine::new(replies.clone())
        .create_surface(&SurfaceDesc::default())
        .unwrap();
    if !enabled {
        surface.set_images_enabled(false);
    }
    let mut state = RenderState::new(&surface);
    surface.inject_output(&sixel());
    surface.inject_output(&kitty());
    surface.inject_output(b"\x1b[c");
    state.update();
    let replies = String::from_utf8_lossy(&replies.0.lock().unwrap()).into_owned();
    (state.image_count(), state.kitty_count(), replies)
}

#[test]
fn images_are_kept_by_default() {
    let (inline, kitty, replies) = run(true);
    // Every placement (the sixel and the kitty image), the kitty one.
    assert_eq!((inline, kitty), (2, 1), "{replies:?}");
    assert!(replies.contains("\x1b[?62;4;6;21;22;52c"), "{replies:?}");
}

#[test]
fn images_off_keeps_no_pixels_and_advertises_none() {
    let (inline, kitty, replies) = run(false);
    assert_eq!((inline, kitty), (0, 0));
    assert!(replies.contains("\x1b[?62;6;21;22;52c"), "{replies:?}");
    assert!(
        !replies.contains("_G"),
        "kitty commands go unanswered: {replies:?}"
    );
}
