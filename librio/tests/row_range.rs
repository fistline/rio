// RenderState::update_rows reads rows by id out of the scrollback and the
// screen without consuming the damage another render state draws from.
#![cfg(not(feature = "pty"))]
use librio::{Engine, RenderState, SurfaceDelegate, SurfaceDesc, SurfaceId};
use std::sync::Arc;

struct Quiet;
impl SurfaceDelegate for Quiet {
    fn wakeup(&self, _: SurfaceId) {}
}

fn surface(scrollback: usize) -> librio::Surface {
    let desc = SurfaceDesc {
        cols: 10,
        rows: 3,
        scrollback,
        ..SurfaceDesc::default()
    };
    Engine::new(Arc::new(Quiet)).create_surface(&desc).unwrap()
}

#[test]
fn rows_are_read_by_id_across_scrollback_and_screen() {
    let s = surface(100);
    s.inject_output(b"r0");
    for n in 1..10 {
        s.inject_output(format!("\r\n\x1b[1mr{n}\x1b[0m").as_bytes());
    }
    let mut rows = RenderState::new(&s);
    // r0..r6 are scrollback, r7..r9 the screen; read across the edge.
    assert_eq!(rows.update_rows(5, 4), 5..9);
    let text: Vec<String> = (0..rows.lines()).map(|l| rows.text_row(l)).collect();
    assert_eq!(text, ["r5", "r6", "r7", "r8"]);
    assert_eq!((rows.row_id(0), rows.row_id(3)), (5, 8));
    let square = *rows.square(1, 0).unwrap();
    assert!(rows
        .style_at(1, 0, &square)
        .flags
        .contains(librio::StyleFlags::BOLD));

    // Past the end and before the start are left out.
    assert_eq!(rows.update_rows(8, 10), 8..10);
    assert_eq!(rows.lines(), 2);
    assert_eq!(rows.update_rows(42, 3), 10..10);
    assert_eq!(rows.lines(), 0);
}

#[test]
fn evicted_rows_are_left_out() {
    let s = surface(4);
    s.inject_output(b"r0");
    for n in 1..20 {
        s.inject_output(format!("\r\nr{n}").as_bytes());
    }
    // 3 screen rows + 4 kept: r13..r19 remain.
    let mut rows = RenderState::new(&s);
    assert_eq!(rows.update_rows(0, 15), 13..15);
    assert_eq!(rows.text_row(0), "r13");
}

#[test]
fn reading_rows_leaves_the_live_damage_to_the_viewport_state() {
    let s = surface(100);
    let mut live = RenderState::new(&s);
    let mut rows = RenderState::new(&s);
    s.inject_output(b"a\r\nb\r\nc\r\nd");
    live.update();
    live.reset_dirty();
    s.inject_output(b"\x1b[1;1Hz");
    rows.update_rows(0, 4);
    live.update();
    assert!(
        live.row_dirty(0),
        "the write is still damage for the viewport"
    );
    assert!(!live.row_dirty(1));
    assert_eq!(live.text_row(0), "z");
    assert_eq!(live.row_id(0), 1, "viewport ids unchanged");
    // And the reading state returns to the viewport on update.
    rows.update();
    assert_eq!(rows.lines(), 3);
    assert_eq!(rows.text_row(0), "z");
    assert_eq!(rows.row_id(0), 1);
}

/// While a full-screen program runs, the rows of the primary screen are read
/// as before it started, also after the size changed under it.
#[test]
fn the_primary_rows_are_read_under_the_alternate_screen() {
    let s = surface(100);
    s.inject_output(b"r0\r\nr1\r\nr2\r\nr3\r\n\x1b]8;;https://e.x\x07r4 long line");
    s.inject_output(b"\x1b]8;;\x07\x1b[?1049h\x1b[Hfull");
    let mut rows = RenderState::new(&s);
    let read = |rows: &mut RenderState| -> Vec<String> {
        rows.update_primary_rows(0, 100);
        (0..rows.lines()).map(|l| rows.text_row(l)).collect()
    };
    assert_eq!(s.primary_scrollback(), 0..3);
    assert_eq!(
        read(&mut rows),
        ["r0", "r1", "r2", "r3", "r4 long li", "ne"]
    );
    assert_eq!(rows.link_at(4, 0), Some("https://e.x"));
    assert_eq!(rows.update_rows(0, 100), 0..3, "the alternate screen's own");
    s.resize(6, 3, 0, 0);
    assert_eq!(s.primary_scrollback(), 0..3);
    let narrow = ["r0", "r1", "r2", "r3", "r4 lon", "g line"];
    assert_eq!(read(&mut rows), narrow);

    let clears = s.primary_scrollback_clears();
    s.inject_output(b"\x1b[3J");
    assert_eq!(s.primary_scrollback_clears(), clears, "not this one's");
    // Counted also when there is nothing left to clear.
    s.inject_output(b"\x1b[?1049l\x1b[3J\x1b[3J");
    assert_eq!(s.primary_scrollback_clears(), clears + 2);
}

/// The prompt a shell draws again after a resize is known by its first row,
/// until the line editor is done with it.
#[test]
fn the_prompt_being_edited_has_a_row() {
    let s = surface(100);
    s.inject_output(b"r0\r\nr1\r\nr2\r\nr3\r\n\x1b[?2004h");
    assert_eq!(s.redrawn_prompt_row(), None);
    s.inject_output(b"\x1b]133;P;k=c;redraw=1\x07top\r\nend% a");
    assert_eq!(s.redrawn_prompt_row(), Some(4));
    s.inject_output(b"\x1b[3J");
    assert_eq!(s.redrawn_prompt_row(), Some(4));
    s.inject_output(b"\r\n\x1b[?2004l");
    assert_eq!(s.redrawn_prompt_row(), None);
}
