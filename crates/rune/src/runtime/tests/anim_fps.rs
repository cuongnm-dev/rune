//! `AnimExt::fps`: an animation with a frame rate of its own wakes the window for its next frame
//! and asks for none before it, as a paced loop does.
use super::*;
use crate::{AnimExt, Live};

struct App {
    fps: f32,
    offset: Live<[f32; 2]>,
    beside: Live<f32>,
}

const SPRING: Spring = Spring::new(0.3, 0.0);

fn view(s: &App, _: &mut Cx<App>) -> El {
    col().size(300.0, 200.0)
        .child(el().key("bound").size(50.0, 50.0).live_offset(s.offset.smooth_with(SPRING.fps(s.fps))))
        .child(el().key("beside").size(50.0, 50.0).live_opacity(s.beside.smooth(SPRING)))
}

fn app(fps: f32) -> (Runtime<App>, Live<[f32; 2]>, Live<f32>) {
    let (offset, beside) = (Live::new([0.0, 0.0]), Live::new(1.0));
    let mut rt = Runtime::new(App { fps, offset: offset.clone(), beside: beside.clone() }, view, (300.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    (rt, offset, beside)
}

fn x(rt: &Runtime<App>) -> f32 {
    let id = rt.tree.nodes.iter().find(|n| n.named("bound")).unwrap().id;
    rt.scene.get(id, rune_motion::prop::OFFSET).map_or(0.0, |o| o.x)
}

#[test]
fn a_paced_binding_wakes_for_its_own_frames_and_lands_where_it_was_sent() {
    let (mut rt, offset, _) = app(30.0);
    offset.set([100.0, 0.0]);
    assert!(!rt.frame(1.0 / 120.0), "nothing asks for the next refresh");
    let mut frames = 0;
    let mut last = x(&rt);
    while let Some(due) = rt.wake_deadline() {
        let gap = due - rt.clock;
        assert!((gap - 1.0 / 30.0).abs() < 1e-4, "frame {frames} comes after {gap} s");
        rt.frame(gap);
        assert!(x(&rt) >= last - 1e-3, "it moves on: {} after {last}", x(&rt));
        last = x(&rt);
        frames += 1;
        assert!(frames < 100, "it must settle");
    }
    assert_eq!(x(&rt), 100.0);
    assert!(frames > 5, "it was drawn on the way: {frames}");
}

#[test]
fn a_paced_binding_moves_by_the_time_that_passed() {
    let (mut paced, paced_offset, _) = app(30.0);
    let (mut full, full_offset, _) = app(0.0);
    paced_offset.set([100.0, 0.0]);
    full_offset.set([100.0, 0.0]);
    paced.frame(1.0 / 120.0);
    assert!(full.frame(1.0 / 120.0), "without a rate every refresh is asked for");
    assert_eq!(full.wake_deadline(), None);
    for _ in 0..4 {
        let due = paced.wake_deadline().unwrap() - paced.clock;
        paced.frame(due);
        for _ in 0..4 { full.frame(1.0 / 120.0); }
        assert!((x(&paced) - x(&full)).abs() < 0.5, "{} against {}", x(&paced), x(&full));
    }
}

#[test]
fn motion_beside_it_keeps_the_displays_rate() {
    let (mut rt, offset, beside) = app(30.0);
    offset.set([100.0, 0.0]);
    beside.set(0.0);
    assert!(rt.frame(1.0 / 120.0));
    let before = x(&rt);
    assert!(rt.frame(1.0 / 120.0));
    assert!(x(&rt) > before, "and it is shown on those frames too");
}
