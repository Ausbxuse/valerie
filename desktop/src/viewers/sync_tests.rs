//! Prose matching, including generated words, ligatures and repeated phrases.
use super::super::prose::{tex_tokens, typst_tokens};
use super::super::select::tests::page;
use super::*;

#[test]
fn typst_prose_only() {
    let src = "#set text(size: 11pt)\n= Springs and *smear* cursors\nThe spring $omega x$ settles @fig-a. // a note\n#figure(image(\"a.png\"), caption: [A damped spring.]) <fig-a>\n#lorem(20)\n";
    let t = typst_tokens(src);
    let words: Vec<(&str, usize)> = t.iter().map(|t| (t.text.as_str(), t.line)).collect();
    assert_eq!(
        words,
        vec![
            ("springs", 1),
            ("and", 1),
            ("smear", 1),
            ("cursors", 1),
            ("the", 2),
            ("spring", 2),
            ("settles", 2),
            ("a", 3),
            ("damped", 3),
            ("spring", 3)
        ]
    );
    assert_eq!(t[5].col, 4, "byte column of 'spring'");
    let tex = tex_tokens("\\section{Method} % c\nWe use $x^2$ and \\cite{he} \\emph{Adam}.\n");
    let w: Vec<&str> = tex.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(w, ["method", "we", "use", "and", "adam"]);
}

fn pdf_of(text: &[&str]) -> Vec<PdfTok> {
    text.iter()
        .enumerate()
        .flat_map(|(wi, w)| {
            norm_tokens(w).into_iter().map(move |t| PdfTok {
                text: t,
                page: 0,
                word: wi,
            })
        })
        .collect()
}

#[test]
fn forward_and_inverse_by_text() {
    let src = "= Intro\nSmooth motion makes an editor feel calm.\n#lorem(3)\nThe spring constant omega sets how fast the cursor settles.\n";
    let st = typst_tokens(src);
    let pdf = pdf_of(&[
        "1", "Intro", "Smooth", "motion", "makes", "an", "editor", "feel", "calm.", "Lorem",
        "ipsum", "dolor.", "The", "spring", "constant", "omega", "sets", "how", "fast", "the",
        "cursor", "settles.",
    ]);
    // line 3, cursor on "omega" (byte 20)
    let (a, b, k) = forward(&pdf, &st, 3, 20, None).unwrap();
    assert_eq!(
        (
            pdf[a].text.as_str(),
            pdf[b].text.as_str(),
            pdf[k].text.as_str()
        ),
        ("the", "settles", "omega")
    );
    // the PDF has words the source has not (`@eq` became "Equation 2"): the
    // range still runs from the line's first word to its last
    let st2 = typst_tokens(
        "x\nThe settling time follows from @eq-vel and is inversely proportional to the\n",
    );
    let pdf2 = pdf_of(&[
        "x",
        "The",
        "settling",
        "time",
        "follows",
        "from",
        "Equation",
        "2",
        "and",
        "is",
        "inversely",
        "proportional",
        "to",
        "the",
        "stiffness",
    ]);
    let (a, b, k) = forward(&pdf2, &st2, 1, 0, None).unwrap();
    assert_eq!((a, b, k), (1, 13, 1));
    // `#lorem(3)` has no prose: placed after the line before it
    let (a, _, _) = forward(&pdf, &st, 2, 0, None).unwrap();
    assert_eq!(pdf[a].text, "lorem");
    // inverse: "omega" in the PDF is line 3, byte 20
    let at = pdf.iter().position(|t| t.text == "omega").unwrap();
    assert_eq!(inverse(&pdf, &st, at), Some((3, 20, true)));
    let at = pdf.iter().position(|t| t.text == "editor").unwrap();
    assert_eq!(inverse(&pdf, &st, at).map(|p| p.0), Some(1));
    // lorem text has no source: the prose before it, not exact
    let mut long = vec!["Smooth", "motion", "makes", "an", "editor", "feel", "calm."];
    long.extend(std::iter::repeat_n("lorem", 40));
    let long = pdf_of(&long);
    assert_eq!(inverse(&long, &st, 30), Some((1, 35, false)), "on \"calm\"");
    // a word that repeats: the n-grams around it decide
    assert_eq!(
        align(&["a", "b", "c", "x", "a", "b", "d"], &["a", "b", "d"], None),
        Some((4, 3 + 2 + 2))
    );
}

#[test]
fn hyphenated_words_join() {
    let p = page(&[
        (100.0, &[(50.0, "were"), (90.0, "consid-")]),
        (
            120.0,
            &[(50.0, "ered"), (90.0, "self-"), (130.0, "attention")],
        ),
    ]);
    let t: Vec<String> = pdf_tokens(&[p]).into_iter().map(|t| t.text).collect();
    assert_eq!(t, ["were", "considered", "self", "attention"]);
}
