// RenderState::row_id stays with a row as it scrolls into the scrollback
// and past rows evicted from it, and while the view is scrolled back.
#![cfg(not(feature = "pty"))]
use librio::{
    Engine, RenderState, SemanticPrompt, SurfaceDelegate, SurfaceDesc, SurfaceId,
};
use std::sync::Arc;

struct Quiet;
impl SurfaceDelegate for Quiet {
    fn wakeup(&self, _: SurfaceId) {}
}

#[test]
fn a_row_keeps_its_id_through_scrollback_and_eviction() {
    let desc = SurfaceDesc {
        cols: 10,
        rows: 3,
        scrollback: 5,
        ..SurfaceDesc::default()
    };
    let surface = Engine::new(Arc::new(Quiet)).create_surface(&desc).unwrap();
    let mut state = RenderState::new(&surface);
    surface.inject_output(b"r0\r\nr1\r\nr2");
    state.update();
    assert_eq!(state.text_row(0), "r0");
    assert_eq!((state.row_id(0), state.row_id(2)), (0, 2));

    // Twenty more rows: the scrollback holds five, r0..r17 are evicted.
    for n in 3..23 {
        surface.inject_output(format!("\r\nr{n}").as_bytes());
    }
    state.update();
    assert_eq!(state.text_row(2), "r22");
    assert_eq!(
        state.row_id(2),
        22,
        "a row's id is its number since the start"
    );

    // Scrolled back, rows keep their ids.
    surface.scroll(2);
    state.update();
    assert_eq!(state.text_row(0), "r18");
    assert_eq!(state.row_id(0), 18);
}

#[test]
fn a_prompt_mark_is_found_by_row_id() {
    let surface = Engine::new(Arc::new(Quiet))
        .create_surface(&SurfaceDesc::default())
        .unwrap();
    let mut state = RenderState::new(&surface);
    surface.inject_output(b"out\r\n\x1b]133;A\x07$ ls\r\n");
    state.update();
    let marked: Vec<u64> = (0..state.lines())
        .filter(|&line| state.rows()[line].semantic_prompt() == SemanticPrompt::Prompt)
        .map(|line| state.row_id(line))
        .collect();
    assert_eq!(marked, vec![1]);
}
