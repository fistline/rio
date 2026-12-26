// Color queries (OSC 10/11/4) are answered from the host's palette once
// it is given, and go unanswered before.
#![cfg(not(feature = "pty"))]
use librio::{
    ColorList, ColorRgb, Engine, NamedColor, Surface, SurfaceDelegate, SurfaceDesc,
    SurfaceId,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Rec(Mutex<Vec<String>>);

impl SurfaceDelegate for Rec {
    fn wakeup(&self, _: SurfaceId) {}
    fn output(&self, _: SurfaceId, bytes: &[u8]) {
        self.0
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(bytes).into_owned());
    }
}

fn setup() -> (Arc<Rec>, Surface) {
    let rec = Arc::new(Rec::default());
    let surface = Engine::new(rec.clone())
        .create_surface(&SurfaceDesc::default())
        .unwrap();
    (rec, surface)
}

fn take(rec: &Rec) -> Vec<String> {
    std::mem::take(&mut *rec.0.lock().unwrap())
}

#[test]
fn unanswered_without_a_palette() {
    let (rec, surface) = setup();
    surface.inject_output(b"\x1b]11;?\x07\x1b]10;?\x07");
    assert!(take(&rec).is_empty());
}

#[test]
fn answered_from_the_palette_in_order() {
    let (rec, surface) = setup();
    let mut colors = ColorList::default();
    colors[NamedColor::Background] = ColorRgb {
        r: 0x11,
        g: 0x22,
        b: 0x33,
    }
    .to_arr();
    colors[NamedColor::Foreground] = ColorRgb {
        r: 0xee,
        g: 0xdd,
        b: 0xcc,
    }
    .to_arr();
    colors[1] = ColorRgb {
        r: 0xcd,
        g: 0x00,
        b: 0x00,
    }
    .to_arr();
    surface.set_default_colors(colors);
    surface.inject_output(b"\x1b]11;?\x07\x1b]10;?\x1b\\\x1b]4;1;?\x07\x1b[c");
    assert_eq!(
        take(&rec),
        vec![
            "\x1b]11;rgb:1111/2222/3333\x07".to_string(),
            "\x1b]10;rgb:eeee/dddd/cccc\x1b\\".to_string(),
            "\x1b]4;1;rgb:cdcd/0000/0000\x07".to_string(),
            "\x1b[?62;4;6;21;22;52c".to_string(),
        ]
    );
}

#[test]
fn a_program_override_wins() {
    let (rec, surface) = setup();
    surface.set_default_colors(ColorList::default());
    surface.inject_output(b"\x1b]11;#445566\x07\x1b]11;?\x07");
    assert_eq!(
        take(&rec),
        vec!["\x1b]11;rgb:4444/5555/6666\x07".to_string()]
    );
}
