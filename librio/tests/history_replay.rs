// `Surface::inject_history`: restored output changes the screen and
// nothing else, live output after it is answered as usual, and a
// sequence cut at the end of the history stays history.
#![cfg(not(feature = "pty"))]
use librio::{
    Action, ClipboardType, Engine, Surface, SurfaceDelegate, SurfaceDesc, SurfaceId,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Rec {
    out: Mutex<Vec<String>>,
    clip: Mutex<Vec<String>>,
    actions: Mutex<Vec<String>>,
}

impl SurfaceDelegate for Rec {
    fn wakeup(&self, _: SurfaceId) {}
    fn action(&self, _: SurfaceId, action: Action) {
        let name = match action {
            Action::SetTitle { .. } => "title",
            Action::RingBell => "bell",
            Action::DesktopNotification { .. } => "notification",
            Action::CommandFinished { .. } => "command-finished",
            _ => "other",
        };
        self.actions.lock().unwrap().push(name.to_string());
    }
    fn clipboard_write(&self, _: SurfaceId, _: ClipboardType, text: String) {
        self.clip.lock().unwrap().push(text);
    }
    fn output(&self, _: SurfaceId, bytes: &[u8]) {
        self.out
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(bytes).into_owned());
    }
}

fn setup() -> (Arc<Rec>, Surface) {
    let rec = Arc::new(Rec::default());
    let engine = Engine::new(rec.clone());
    let surface = engine.create_surface(&SurfaceDesc::default()).unwrap();
    (rec, surface)
}

fn take(rec: &Rec) -> (Vec<String>, Vec<String>, Vec<String>) {
    (
        std::mem::take(&mut *rec.out.lock().unwrap()),
        std::mem::take(&mut *rec.clip.lock().unwrap()),
        std::mem::take(&mut *rec.actions.lock().unwrap()),
    )
}

const EFFECTS: &[u8] = b"\x1b[6n\x1b[c\x1b[>c\x1b[>q\x1b[?2026$p\x1b]52;c;cHJvYmU=\x07\
\x1b]2;restored\x07\x07\x1b]777;notify;t;b\x07\x1b]133;C\x07\x1b]133;D;0\x07";

#[test]
fn inject_output_replies_and_acts() {
    let (rec, surface) = setup();
    surface.inject_output(EFFECTS);
    let (out, clip, actions) = take(&rec);
    assert_eq!(out.len(), 5, "DSR, DA1, DA2, XTVERSION, DECRQM: {out:?}");
    assert_eq!(clip, vec!["probe".to_string()]);
    assert!(actions.contains(&"title".to_string()), "{actions:?}");
    assert!(actions.contains(&"bell".to_string()), "{actions:?}");
}

#[test]
fn history_is_silent_and_live_still_replies() {
    let (rec, surface) = setup();
    surface.inject_history(EFFECTS);
    assert_eq!(take(&rec), (vec![], vec![], vec![]));
    surface.inject_output(b"\x1b[6n");
    assert_eq!(take(&rec).0, vec!["\x1b[1;1R".to_string()]);
}

#[test]
fn history_still_draws() {
    let (_rec, surface) = setup();
    surface.inject_history(b"\x1b]2;restored\x07hello");
    assert!(surface.dump().contains("hello"));
}

#[test]
fn a_sequence_cut_at_the_end_of_history_stays_history() {
    let (rec, surface) = setup();
    surface.inject_history(b"ab\x1b[6");
    surface.inject_output(b"n\x1b[6n");
    // The `n` ends the restored DSR (dropped); the live one is answered,
    // and nothing of the cut sequence is drawn.
    assert_eq!(take(&rec).0, vec!["\x1b[1;3R".to_string()]);
    assert!(!surface.dump().contains("ab6n"));
    surface.inject_history(b"\x1b]52;c;cHJv");
    surface.inject_output(b"YmU=\x07");
    assert_eq!(take(&rec), (vec![], vec![], vec![]));
    surface.inject_output(b"\x1b]52;c;cHJvYmU=\x07");
    assert_eq!(take(&rec).1, vec!["probe".to_string()]);
}

#[test]
fn a_character_cut_at_the_end_of_history_is_drawn_once() {
    let (rec, surface) = setup();
    let han = "\u{d55c}".as_bytes();
    surface.inject_history(&han[..1]);
    surface.inject_output(&han[1..]);
    surface.inject_output(b"\x1b[6n");
    assert_eq!(take(&rec).0, vec!["\x1b[1;3R".to_string()]);
}

#[test]
fn a_frame_history_opened_still_answers_live_queries() {
    let (rec, surface) = setup();
    surface.inject_history(b"\x1b[?2026hab");
    surface.inject_output(b"\x1b[6n\x1b[?2026l");
    assert_eq!(take(&rec).0, vec!["\x1b[1;3R".to_string()]);
}
