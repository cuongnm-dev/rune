//! `Markdown::block_frame` and `Markdown::table_row_frame`.

use std::cell::RefCell;
use std::rc::Rc;

use rune::{Cx, Env, Runtime, col};

use super::*;

const SRC: &str = "# Title\n\nWords.\n\n- one\n\n> [!WARNING]\n> Care.\n\n| Item | Q2 | Q3 |\n|---|---:|---:|\n| Cost | 1 | 2 |\n| **Total** | **3** | |\n";

type Seen<T> = Rc<RefCell<Vec<T>>>;

#[derive(Clone, Default)]
struct Log {
    blocks: Seen<(String, BlockKind)>,
    rows: Seen<RowFrame>,
}

fn run(log: Log) -> Runtime<Log> {
    let view = |log: &Log, _: &mut Cx<Log>| {
        let Log { blocks, rows } = log.clone();
        let md = Markdown::new(SRC)
            .block_frame(move |e, b| {
                blocks.borrow_mut().push((b.key.to_owned(), b.kind));
                if b.kind == BlockKind::Paragraph { e.pl(30.0) } else { e }
            })
            .table_row_frame(move |e, r| {
                rows.borrow_mut().push(*r);
                e
            });
        col().w(400.0).child(md.render(&MarkdownStyle::neutral(true)))
    };
    let mut rt = Runtime::new(log, view, (400.0, 600.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn every_top_level_block_and_row_is_framed_once() {
    let log = Log::default();
    let rt = run(log.clone());
    let Log { blocks, rows } = log;
    let kinds: Vec<BlockKind> = blocks.borrow().iter().map(|b| b.1).collect();
    assert_eq!(kinds, [BlockKind::Heading(1), BlockKind::Paragraph, BlockKind::List, BlockKind::Quote(Some(Alert::Warning)), BlockKind::Table]);
    assert_eq!(blocks.borrow()[1].0, "b1");
    let row = |row, strong| RowFrame { row, rows: 2, strong };
    assert_eq!(*rows.borrow(), [row(None, false), row(Some(0), false), row(Some(1), true)]);
    // The key and the space above stay on what the frame returned.
    let words = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("b1")).expect("the paragraph");
    assert!(words.rect[1] > 0.0 && words.text.as_deref() == Some("Words."), "{words:?}");
}
