//! Edges on layered diagrams: each routed through [`Ctx`], broken where its label sits, with its
//! heads at both ends and a hover trace.

use rune::{Align, Color, TextStyle};

use super::draw::{Edge, Head, Line};
use super::route::{Ctx, Route, crossed, rounded};
use crate::canvas::parts::{Kind, Part};
use crate::canvas::{Canvas, Measured, arrowhead, diamond_head, ellipse, lerp, over_color, rounded_rect, unit};
use crate::{DiagramStyle, adapt_stroke};

/// An arrowhead's length past its line's width, about Mermaid's 8 px marker.
const ARROW: f32 = 7.0;

/// How far a node's edge to itself reaches out from its side.
pub(crate) const LOOP: f32 = 24.0;

/// The room a label takes on its edge: its text with a little air, where the line breaks off.
pub(crate) fn label_box(m: &Measured) -> [f32; 2] {
    [m.size[0] + 12.0, m.size[1] + 6.0]
}

/// A subgraph's title drawn from `at`, with a little air.
pub(crate) fn title_box(m: &Measured, at: [f32; 2]) -> [f32; 4] {
    [at[0] - 4.0, at[1] - 4.0, at[0] + m.size[0] + 4.0, at[1] + m.size[1] + 4.0]
}

/// How far a head of kind `h` takes its end of the line back.
pub(crate) fn inset(h: Head) -> f32 {
    match h {
        Head::None => 0.0,
        Head::Arrow => ARROW * 0.7,
        Head::Circle => 8.0,
        Head::Contains => 12.0,
        Head::Cross => 4.0,
        Head::OpenTriangle => 10.0,
        Head::DiamondFilled | Head::DiamondOpen => 12.0,
        Head::OnlyOne | Head::ZeroOrOne | Head::OneOrMore | Head::ZeroOrMore => 0.0,
    }
}

/// An edge label's text: the diagram's text, a little quieter than a node's.
fn label_ink(paint: &DiagramStyle) -> Color {
    paint.text.alpha(paint.text.a * 0.86)
}

/// The chip under an edge label: `back` (what it sits on) lifted a shade toward the text.
fn label_chip(back: Color, paint: &DiagramStyle) -> Color {
    over_color(paint.text.alpha(0.05), back)
}

/// The colour and width `e` draws in.
fn pen(e: &Edge, paint: &DiagramStyle) -> (Color, f32) {
    let width = e.style.width.unwrap_or(match e.line {
        Line::Thick => 2.5,
        _ => 1.25,
    });
    let color = e.style.stroke.map_or(paint.line, |col| adapt_stroke(paint.line, col, paint.node_fill.to_oklab()[0] < 0.5));
    (color, width)
}

/// Every edge routed through `ctx`, with its label in a gap in the line (on a pill of `backs[i]`
/// where it would cover a subgraph's border); each edge's drawing and label are kept as a trace
/// so hovering either node, the edge or its label lights them up. Where an edge still has to
/// cross a subgraph's title (`titles`), the line breaks around it the way it does around its label.
#[allow(clippy::too_many_arguments)]
pub(crate) fn edges(c: &mut Canvas, ctx: &Ctx, edges: &[Edge], labels: &[Option<Measured>], backs: &[Color], titles: &[[f32; 4]], flip: bool, font: TextStyle, paint: &DiagramStyle) {
    let routes: Vec<Option<(Route, Option<[f32; 4]>)>> = (0..edges.len())
        .map(|i| {
            let e = &edges[i];
            (ctx.placed.paths[i].len() > 1).then(|| {
                let ends = [(e.from, e.on_cluster[0]), (e.to, e.on_cluster[1])].map(|(v, on)| on.is_none().then_some(v));
                let r = ctx.route(i, ends, flip, [inset(e.start), inset(e.end)]);
                let gap = labels[i].as_ref().zip(r.label).map(|(m, at)| {
                    let s = label_box(m);
                    [at[0] - s[0] / 2.0, at[1] - s[1] / 2.0, at[0] + s[0] / 2.0, at[1] + s[1] / 2.0]
                });
                (r, gap)
            })
        })
        .collect();
    // An edge hops over the others where it runs across the ranks.
    let level = usize::from(!ctx.across);
    let hops = |i: usize, a: [f32; 2], b: [f32; 2]| {
        let others = routes.iter().zip(edges).enumerate().filter(|(j, (_, e))| *j != i && e.line != Line::Invisible);
        if (a[level] - b[level]).abs() < 0.1 { crossed(a, b, others.filter_map(|(_, (r, _))| Some(r.as_ref()?.0.corners.as_slice()))) } else { Vec::new() }
    };
    for (i, e) in edges.iter().enumerate() {
        c.part(Some(Part::Index(Kind::Edge, i)));
        let start = c.ops.len();
        let (color, _) = pen(e, paint);
        let back = backs.get(i).copied().unwrap_or(paint.surface);
        let mut lit_label = None;
        match &routes[i] {
            None => {
                let at = self_loop(c, e, ctx.screen(ctx.placed.centers[e.from]), ctx.sizes[e.from], ctx.across, paint);
                if let Some(m) = &labels[i] {
                    let b = label_box(m);
                    let mid = if ctx.across { [at[0], at[1] + b[1] / 2.0] } else { [at[0] + b[0] / 2.0, at[1]] };
                    lit_label = Some((c.labels.len(), [mid[0] - b[0] / 2.0, mid[1] - b[1] / 2.0, mid[0] + b[0] / 2.0, mid[1] + b[1] / 2.0], back));
                    c.label(m, mid, font, label_ink(paint), Align::Center);
                }
            }
            Some((r, gap)) => {
                let curve = rounded(&r.corners, |a, b| hops(i, a, b));
                let curve_box = curve.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| {
                    [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
                });
                let hits_curve = |rect: [f32; 4]| {
                    curve_box[2] >= rect[0] && curve_box[0] <= rect[2] && curve_box[3] >= rect[1] && curve_box[1] <= rect[3]
                };
                let mut runs = vec![curve.clone()];
                for rect in gap.iter().copied().chain(titles.iter().copied()) {
                    if hits_curve(rect) {
                        runs = runs.iter().flat_map(|run| outside(run, rect)).collect();
                    }
                }
                connector(c, &runs, [(r.tips[0], r.dirs[0]), (r.tips[1], r.dirs[1])], e, paint);
                if let (Some(m), Some(at), Some(g)) = (&labels[i], r.label, *gap) {
                    // Every label sits on a chip a shade off what's behind it, so it reads as the
                    // edge's tag (and hides a subgraph's border it lands on, as the line does).
                    let chip = [g[0] + 1.0, g[1] + 1.0, g[2] - 1.0, g[3] - 1.0];
                    c.fill(rounded_rect(chip[0], chip[1], chip[2], chip[3], 6.0), label_chip(back, paint));
                    lit_label = Some((c.labels.len(), g, back));
                    c.label(m, at, font, label_ink(paint), Align::Center);
                }
            }
        }
        // A label with no text draws nothing, so nothing lights.
        let lit_label = lit_label.filter(|l| l.0 < c.labels.len());
        c.trace(e.from, e.to, start, color, lit_label);
    }
    c.part(None);
}

/// The runs of `curve` outside `rect` (`[x0, y0, x1, y1]`), cut where they cross its edge.
pub(crate) fn outside(curve: &[[f32; 2]], rect: [f32; 4]) -> Vec<Vec<[f32; 2]>> {
    let mut runs: Vec<Vec<[f32; 2]>> = vec![Vec::new()];
    for w in curve.windows(2) {
        let (a, b) = (w[0], w[1]);
        let run = runs.last_mut().unwrap();
        if run.is_empty() {
            run.push(a);
        }
        match inside_span(a, b, rect) {
            None => run.push(b),
            Some((t0, t1)) => {
                if t0 > 0.0 {
                    run.push(lerp(a, b, t0));
                }
                let mut next = Vec::new();
                if t1 < 1.0 {
                    next.extend([lerp(a, b, t1), b]);
                }
                runs.push(next);
            }
        }
    }
    runs.retain(|r| r.len() >= 2);
    runs
}

/// The part of `a`→`b` inside `rect`, as a range of `t` (Liang–Barsky).
fn inside_span(a: [f32; 2], b: [f32; 2], rect: [f32; 4]) -> Option<(f32, f32)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d[0], a[0] - rect[0]), (d[0], rect[2] - a[0]), (-d[1], a[1] - rect[1]), (d[1], rect[3] - a[1])] {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 { t0 = t0.max(r) } else { t1 = t1.min(r) }
        }
    }
    (t0 < t1).then_some((t0, t1))
}

/// Draws `e` along `runs` (its curve, broken where a label sits) with its heads at `tips`
/// (`[start, end]`, each a tip and the unit direction it points).
pub(crate) fn connector(c: &mut Canvas, runs: &[Vec<[f32; 2]>], tips: [([f32; 2], [f32; 2]); 2], e: &Edge, paint: &DiagramStyle) {
    let (color, width) = pen(e, paint);
    for run in runs {
        match e.line {
            Line::Invisible => return,
            Line::Dotted => c.dashed(run, width, color, 3.0, 3.0),
            _ => c.stroke(run.clone(), false, width, color),
        }
    }
    head(c, e.end, tips[1].0, tips[1].1, width, color, paint);
    head(c, e.start, tips[0].0, tips[0].1, width, color, paint);
}

fn head(c: &mut Canvas, h: Head, tip: [f32; 2], d: [f32; 2], width: f32, color: Color, paint: &DiagramStyle) {
    let back = |by: f32| [tip[0] - d[0] * by, tip[1] - d[1] * by];
    match h {
        Head::None => {}
        Head::Arrow => c.fill(arrowhead(tip, d, ARROW + width, 5.0 + width * 1.6), color),
        Head::OpenTriangle => c.shape(arrowhead(tip, d, 10.0, 9.0), paint.node_fill, color, width),
        Head::DiamondFilled => c.fill(diamond_head(tip, d, 12.0, 8.0), color),
        Head::DiamondOpen => c.shape(diamond_head(tip, d, 12.0, 8.0), paint.node_fill, color, width),
        Head::Circle => c.shape(ellipse(back(4.0), 4.0, 4.0), paint.node_fill, color, width),
        Head::Contains => {
            let (m, n) = (back(6.0), [-d[1], d[0]]);
            c.shape(ellipse(m, 6.0, 6.0), paint.node_fill, color, width);
            c.stroke(vec![back(0.0), back(12.0)], false, width, color);
            c.stroke(vec![[m[0] + n[0] * 6.0, m[1] + n[1] * 6.0], [m[0] - n[0] * 6.0, m[1] - n[1] * 6.0]], false, width, color);
        }
        Head::Cross => {
            let m = back(4.0);
            let (a, b) = ([d[0] + d[1], d[1] - d[0]], [d[0] - d[1], d[1] + d[0]]);
            let k = 3.5 / std::f32::consts::SQRT_2;
            c.stroke(vec![[m[0] - a[0] * k, m[1] - a[1] * k], [m[0] + a[0] * k, m[1] + a[1] * k]], false, width, color);
            c.stroke(vec![[m[0] - b[0] * k, m[1] - b[1] * k], [m[0] + b[0] * k, m[1] + b[1] * k]], false, width, color);
        }
        Head::OnlyOne | Head::ZeroOrOne | Head::OneOrMore | Head::ZeroOrMore => crow(c, h, tip, d, width, color, paint),
    }
}

/// A crow's-foot cardinality at `tip`: a foot for many, a bar for one, a ring for zero, with the
/// inner mark (minimum) furthest from the entity.
fn crow(c: &mut Canvas, h: Head, tip: [f32; 2], d: [f32; 2], width: f32, color: Color, paint: &DiagramStyle) {
    let back = |by: f32| [tip[0] - d[0] * by, tip[1] - d[1] * by];
    let n = [-d[1], d[0]];
    let bar = |c: &mut Canvas, at: [f32; 2]| c.stroke(vec![[at[0] + n[0] * 6.0, at[1] + n[1] * 6.0], [at[0] - n[0] * 6.0, at[1] - n[1] * 6.0]], false, width, color);
    let many = matches!(h, Head::OneOrMore | Head::ZeroOrMore);
    if many {
        let heel = back(12.0);
        for side in [1.0, -1.0] {
            c.stroke(vec![heel, [tip[0] + n[0] * 6.5 * side, tip[1] + n[1] * 6.5 * side]], false, width, color);
        }
    } else {
        bar(c, back(5.0));
    }
    let inner = if many { 16.0 } else { 10.0 };
    match h {
        Head::OnlyOne | Head::OneOrMore => bar(c, back(inner)),
        _ => c.shape(ellipse(back(inner + 4.0), 4.0, 4.0), paint.surface, color, width),
    }
}

/// A loop off the node's right side, or its underside where edges come in from the side
/// (`across`); returns the middle of its outer stretch, past which its label goes.
fn self_loop(c: &mut Canvas, e: &Edge, ctr: [f32; 2], size: [f32; 2], across: bool, paint: &DiagramStyle) -> [f32; 2] {
    // `out` from the side and `on` along it from the node's centre.
    let at = |out: f32, on: f32| if across { [ctr[0] + on, ctr[1] + size[1] / 2.0 + out] } else { [ctr[0] + size[0] / 2.0 + out, ctr[1] + on] };
    let on = (size[usize::from(!across)] / 4.0).min(LOOP / 2.0);
    let mut path = [at(0.0, -on), at(LOOP, -on), at(LOOP, on), at(0.0, on)];
    let (dirs, tips) = ([unit(path[1], path[0]), unit(path[2], path[3])], [path[0], path[3]]);
    for (k, (i, h)) in [(0, e.start), (3, e.end)].into_iter().enumerate() {
        path[i] = [tips[k][0] - dirs[k][0] * inset(h), tips[k][1] - dirs[k][1] * inset(h)];
    }
    connector(c, &[rounded(&path, |_, _| Vec::new())], [(tips[0], dirs[0]), (tips[1], dirs[1])], e, paint);
    at(LOOP, 0.0)
}
