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
fn input_mode_bits_name_each_mouse_and_focus_mode() {
    let s = surface();
    // Alternate scroll is on by default (as in xterm's `alternateScroll`
    // resource); take it off so each case is read on its own.
    assert_eq!(s.input_mode_bits(), 1 << 5);
    s.inject_output(b"\x1b[?1007l");
    assert_eq!(s.input_mode_bits(), 0);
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
        (b"\x1b[?25l", b"\x1b[?25h", 1 << 13),
        (b"\x1b[>1u", b"\x1b[<u", 1 << 14),
        (b"\x1b[=31u", b"\x1b[=0u", 0b1_1111 << 14),
        (b"\x1b[>4;1m", b"\x1b[>4;0m", 1 << 19),
        (b"\x1b[>4;2m", b"\x1b[>4m", 1 << 20),
    ];
    for (on, off, bits) in cases {
        s.inject_output(on);
        assert_eq!(
            s.input_mode_bits(),
            *bits,
            "{:?}",
            String::from_utf8_lossy(on)
        );
        s.inject_output(off);
        assert_eq!(s.input_mode_bits(), 0, "{:?}", String::from_utf8_lossy(off));
    }
}

// mode_bits keeps its four bits, whatever else is on, so a host that
// compares it whole (as librio's own mode_bits_track_private_modes does)
// reads the same value it read before the input modes were named.
#[test]
fn mode_bits_stay_the_four_original_bits() {
    let s = surface();
    // Alternate scroll is on by default; it is not one of the four.
    assert_eq!(s.mode_bits(), 0);
    s.inject_output(b"\x1b[?1004h\x1b=\x1b[?1006h\x1b[?1005h");
    assert_eq!(s.mode_bits(), 0);
    for on in [
        &b"\x1b[?9h"[..],
        b"\x1b[?1000h",
        b"\x1b[?1002h",
        b"\x1b[?1003h",
    ] {
        s.inject_output(on);
        assert_eq!(s.mode_bits(), 1, "{:?}", String::from_utf8_lossy(on));
    }
    s.inject_output(b"\x1b[?1h\x1b[?1049h\x1b[?2004h");
    assert_eq!(s.mode_bits(), 0b1111);
    // The modes it leaves out are still on, read through input_mode_bits.
    let input = s.input_mode_bits();
    assert_eq!(input & 0b1111, 0b1111);
    // SGR (11) gave way to UTF-8 (12), and each mouse mode to the next.
    for bit in [4, 5, 6, 10, 12] {
        assert_ne!(input & (1 << bit), 0, "bit {bit}");
    }
}

#[test]
fn rows_are_numbered_from_where_the_host_says() {
    let s = surface();
    s.number_rows_from(1_000);
    let mut state = librio::RenderState::new(&s);
    state.update();
    assert_eq!(state.row_id(0), 1_000);
    s.inject_output(b"\r\n".repeat(state.lines()).as_slice());
    state.update();
    assert_eq!(state.row_id(0), 1_001);
}

#[test]
fn a_synchronized_update_tells_when_it_runs_out() {
    let s = surface();
    assert!(s.sync_update_deadline().is_none());
    s.inject_output(b"\x1b[?2026hHELLO");
    assert!(s.sync_update_deadline().is_some());
    s.inject_output(b"\x1b[?2026l");
    assert!(s.sync_update_deadline().is_none());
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
