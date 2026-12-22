use parley::PositionedLayoutItem;
use rune_core::tok::{Family, TextStyle};

use super::{bit, nudge, wght_axis};
use crate::TextSystem;

const GEIST: &[u8] = include_bytes!("../../../../www/public/fonts/geist.ttf");

/// The font and `wght` coordinate (axis 0) of the first run of `text` shaped at `weight`.
fn shaped(t: &mut TextSystem, text: &str, weight: f32) -> (parley::FontData, i16) {
    let style = TextStyle::new(14.0, weight).family(Family::Named("Geist"));
    let layout = t.layout_rich(text, &[], style, 1.0, None);
    let line = layout.lines().next().unwrap();
    let Some(PositionedLayoutItem::GlyphRun(run)) = line.items().next() else { panic!("no glyph run") };
    let coord = run.run().normalized_coords().first().map_or(0, |c| c.to_bits());
    (run.run().font().clone(), coord)
}

#[test]
fn a_named_weight_paints_at_the_shifted_masters_coordinate() {
    let mut t = TextSystem::new(&[GEIST], ("Geist", "Geist"));
    let (font, light) = shaped(&mut t, "Hamburgefonstiv", 450.0);
    let (_, dark) = shaped(&mut t, "Hamburgefonstiv", 400.0);
    let mask = [450.0, 550.0, 650.0].iter().filter_map(|&w| bit(w)).fold(0, |m, b| m | b);
    let axis = wght_axis(&font, -50.0, mask).unwrap();
    // Skrifa's coordinate for 450 is the one harfrust shaped at, and 450 paints at 400's.
    assert!(axis.moves.contains(&(light, dark)), "{:?} lacks ({light}, {dark})", axis.moves);
    // A weight the app did not name keeps its own: no move starts at 400's coordinate.
    assert!(axis.moves.iter().all(|m| m.0 != dark));
}

#[test]
fn a_lighter_glyph_is_centred_in_its_shaped_advance() {
    let mut t = TextSystem::new(&[GEIST], ("Geist", "Geist"));
    let (font, light) = shaped(&mut t, "o", 650.0);
    let (_, dark) = shaped(&mut t, "o", 600.0);
    let glyph = skrifa::MetadataProvider::charmap(&skrifa::FontRef::new(GEIST).unwrap()).map('o').unwrap().to_u32();
    // Half of what 50 lighter loses of the advance: right of the pen, well under a hundredth em.
    let n = nudge(&font, 1, (0, light), &[dark], glyph);
    assert!(n > 0.0 && n < 0.01, "{n}");
}
