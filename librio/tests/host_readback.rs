// What a host that draws the screen elsewhere reads back from a surface:
// the input modes behind its pointer decisions, the title after a restore
// that reported nothing, and where the injected stream may be cut.
#![cfg(not(feature = "pty"))]
use librio::{Engine, SurfaceDelegate, SurfaceDesc, SurfaceId};
use std::sync::Arc;

struct Quiet;
impl SurfaceDelegate for Quiet {
    fn wakeup(&self, _: SurfaceId) {}
}

fn surface() -> librio::Surface {
    Engine::new(Arc::new(Quiet))
        .create_surface(&SurfaceDesc::default())
        .unwrap()
}

#[test]
fn mode_bits_name_each_mouse_and_focus_mode() {
    let s = surface();
    // Alternate scroll is on by default (as in xterm's `alternateScroll`
    // resource); take it off so each case is read on its own.
    assert_eq!(s.mode_bits(), 1 << 5);
    s.inject_output(b"\x1b[?1007l");
    assert_eq!(s.mode_bits(), 0);
    let cases: &[(&[u8], &[u8], u32)] = &[
        (b"\x1b[?1004h", b"\x1b[?1004l", 1 << 4),
        (b"\x1b[?1007h", b"\x1b[?1007l", 1 << 5),
        (b"\x1b=", b"\x1b>", 1 << 6),
        (b"\x1b[?9h", b"\x1b[?9l", 1 | 1 << 7),
        (b"\x1b[?1000h", b"\x1b[?1000l", 1 | 1 << 8),
        (b"\x1b[?1002h", b"\x1b[?1002l", 1 | 1 << 9),
        (b"\x1b[?1003h", b"\x1b[?1003l", 1 | 1 << 10),
        (b"\x1b[?1006h", b"\x1b[?1006l", 1 << 11),
        (b"\x1b[?1005h", b"\x1b[?1005l", 1 << 12),
    ];
    for (on, off, bits) in cases {
        s.inject_output(on);
        assert_eq!(s.mode_bits(), *bits, "{:?}", String::from_utf8_lossy(on));
        s.inject_output(off);
        assert_eq!(s.mode_bits(), 0, "{:?}", String::from_utf8_lossy(off));
    }
}

#[test]
fn the_title_is_read_back_after_a_history_restore() {
    let s = surface();
    s.inject_history(b"\x1b]2;restored\x07");
    assert_eq!(s.title(), "restored");
    s.inject_output(b"\x1b]0;live\x07");
    assert_eq!(s.title(), "live");
}

#[test]
fn the_parser_is_idle_only_between_sequences() {
    let s = surface();
    assert!(s.parser_idle(), "nothing injected yet");
    s.inject_output(b"text\x1b[3");
    assert!(!s.parser_idle(), "inside CSI");
    s.inject_output(b"1m");
    assert!(s.parser_idle());
    s.inject_history(b"\x1b]2;half");
    assert!(!s.parser_idle(), "inside OSC");
    s.inject_output(b"\x07");
    assert!(s.parser_idle());
    s.inject_output("한".as_bytes().split_at(1).0);
    assert!(!s.parser_idle(), "inside a UTF-8 character");
}
