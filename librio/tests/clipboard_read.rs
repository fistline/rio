// OSC 52 reads go to the delegate's policy: declined by default,
// answered with the text it returns.
#![cfg(not(feature = "pty"))]
use librio::{ClipboardType, Engine, Surface, SurfaceDelegate, SurfaceDesc, SurfaceId};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Rec {
    allow: Option<String>,
    out: Mutex<Vec<String>>,
    asked: Mutex<Vec<ClipboardType>>,
}

impl SurfaceDelegate for Rec {
    fn wakeup(&self, _: SurfaceId) {}
    fn clipboard_read(&self, _: SurfaceId, kind: ClipboardType) -> Option<String> {
        self.asked.lock().unwrap().push(kind);
        self.allow.clone()
    }
    fn output(&self, _: SurfaceId, bytes: &[u8]) {
        self.out
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(bytes).into_owned());
    }
}

fn setup(allow: Option<&str>) -> (Arc<Rec>, Surface) {
    let rec = Arc::new(Rec {
        allow: allow.map(str::to_string),
        ..Rec::default()
    });
    let surface = Engine::new(rec.clone())
        .create_surface(&SurfaceDesc::default())
        .unwrap();
    (rec, surface)
}

#[test]
fn declined_by_default_and_the_next_reply_still_goes_out() {
    let (rec, surface) = setup(None);
    surface.inject_output(b"\x1b]52;c;?\x07\x1b[6n");
    assert_eq!(*rec.asked.lock().unwrap(), vec![ClipboardType::Clipboard]);
    assert_eq!(*rec.out.lock().unwrap(), vec!["\x1b[1;1R".to_string()]);
}

#[test]
fn answered_with_what_the_policy_returns() {
    let (rec, surface) = setup(Some("probe"));
    surface.inject_output(b"\x1b]52;c;?\x07");
    assert_eq!(
        *rec.out.lock().unwrap(),
        vec!["\x1b]52;c;cHJvYmU=\x07".to_string()]
    );
}
