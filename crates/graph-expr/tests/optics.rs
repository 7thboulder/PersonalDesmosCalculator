//! The optics rows: lens, mirror, lenses, refract and fringes, each
//! drawing a whole row and naming its image or angles.

use graph_expr::{analyze, RowAnalysis, RowInput};

fn last(latex: &[&str]) -> RowAnalysis {
    let inputs: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: (*l).into(),
            ..Default::default()
        })
        .collect();
    let r = analyze(&inputs).pop().unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    r
}

#[test]
fn a_converging_lens_forms_a_real_inverted_image() {
    let r = last(&[
        "P=\\left(-30,2\\right)",
        "\\operatorname{lens}\\left(10,P\\right)",
    ]);
    assert_eq!(
        r.verdict.as_deref(),
        Some("d_{o}=30,\\ d_{i}=15,\\ m=-0.5\\ \\ \\text{(real, inverted, reduced)}")
    );
    // The lens, the object and image arrows, and three rays in and out.
    assert!(r.picture.len() >= 10);
    assert_eq!(r.points, vec![[-10.0, 0.0], [10.0, 0.0]]);
}

#[test]
fn inside_the_focus_the_image_is_virtual() {
    let r = last(&["\\operatorname{lens}\\left(4,\\left(-2,1\\right)\\right)"]);
    assert!(r.verdict.unwrap().contains("virtual, upright, enlarged"));
    assert!(r.picture.iter().any(|s| s.dashed));
}

#[test]
fn mirrors_and_diverging_lenses() {
    let r = last(&["\\operatorname{mirror}\\left(4,\\left(-12,2\\right)\\right)"]);
    assert!(r.verdict.unwrap().contains("d_{i}=6"));
    let r = last(&["\\operatorname{mirror}\\left(-4,\\left(-12,2\\right)\\right)"]);
    assert!(r.verdict.unwrap().contains("virtual, upright, reduced"));
    let r = last(&["\\operatorname{lens}\\left(-4,\\left(-4,2\\right)\\right)"]);
    assert!(r.verdict.unwrap().contains("d_{i}=-2"));
}

#[test]
fn lens_systems_chain_their_images() {
    // 1/3 + 1/d = 1/2 puts the first image at x = -1 (m = -2); then
    // 4 from a 2.5 lens: 20/3 past it, m = -5/3.
    let r = last(&[
        "\\operatorname{lenses}\\left(\\left[-7,3\\right],\\left[2,2.5\\right],\\left(-10,1\\right),7\\right)",
    ]);
    let v = r.verdict.unwrap();
    assert!(v.contains("x_{i}=9.667") && v.contains("m=3.333"), "{v}");
}

#[test]
fn snells_law_and_total_internal_reflection() {
    let r = last(&["\\operatorname{refract}\\left(1,1.5,0.5\\right)"]);
    assert_eq!(r.verdict.as_deref(), Some("\\theta_{2}=0.3253"));
    let r = last(&["\\operatorname{refract}\\left(1.5,1,1.2\\right)"]);
    assert_eq!(
        r.verdict.as_deref(),
        Some("\\text{total internal reflection},\\ \\theta_{c}=0.7297")
    );
}

#[test]
fn fringes_follow_the_intensity() {
    let r = last(&[
        "I\\left(x\\right)=\\cos^{2}\\left(x\\right)",
        "\\operatorname{fringes}\\left(I,550\\right)",
    ]);
    // The dark screen, then a lit slice wherever cos² x is above 0.
    assert!(r.picture.len() > 500);
    let err = |l: &str| {
        let inputs = [RowInput {
            id: 0,
            latex: l.into(),
            ..Default::default()
        }];
        analyze(&inputs).pop().unwrap().error
    };
    assert!(err("\\operatorname{lens}\\left(0,\\left(-2,1\\right)\\right)").is_some());
    assert!(err("\\operatorname{lens}\\left(3,\\left(2,1\\right)\\right)").is_some());
    assert!(err("1+\\operatorname{lens}\\left(3,\\left(-2,1\\right)\\right)").is_some());
}
