//! Tests of `pdfium` against a small PDF written here: page sizes, a render (also saved as
//! `target/viewers-shots/pdf-page.png` to look at), a turned render, and search hits.

use std::path::{Path, PathBuf};

use futures::executor::block_on;

use super::{find, render, sizes};
use crate::viewers::layout::Rotation;

/// A two-page PDF: a Letter page saying "Hello valerie" in big type, then a landscape page.
fn write_pdf(dir: &Path) -> PathBuf {
    let text = "BT /F1 48 Tf 72 680 Td (Hello valerie) Tj ET 0 0 1 rg 72 400 200 100 re f";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 792 612] /Contents 7 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        "<< /Length 44 >>\nstream\nBT /F1 24 Tf 72 300 Td (valerie again) Tj ET\nendstream"
            .to_string(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).bytes());
    }
    let xref = pdf.len();
    pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for o in offsets {
        pdf.extend(format!("{o:010} 00000 n \n").bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    pdf.extend(trailer.bytes());
    let path = dir.join("two.pdf");
    std::fs::write(&path, pdf).expect("write the pdf");
    path
}

fn shots() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/viewers-shots");
    std::fs::create_dir_all(&dir).expect("shots dir");
    dir
}

#[test]
fn sizes_renders_and_hits() {
    let dir = shots();
    let path = write_pdf(&dir);
    let got = block_on(sizes(&path)).expect("answered").expect("sizes");
    assert_eq!(got, vec![(612.0, 792.0), (792.0, 612.0)]);

    let page = block_on(render(&path, 0, 612, Rotation(0), None))
        .unwrap()
        .expect("render");
    assert_eq!(page.image.dimensions(), (612, 792));
    // BGRA: the blue box (PDF y 400..500 → rows 292..392) has its blue first
    let [b, g, r, _] = page.image.get_pixel(150, 340).0;
    assert_eq!((b, g, r), (255, 0, 0), "blue in BGRA order");
    let inked = page.image.pixels().filter(|p| p.0[1] < 100).count();
    assert!(inked > 2000, "text and box drawn: {inked} dark px");
    let mut rgba = page.image.clone();
    rgba.pixels_mut().for_each(|p| p.0.swap(0, 2));
    rgba.save(dir.join("pdf-page.png")).expect("save the png");

    let turned = block_on(render(&path, 0, 400, Rotation(90), None))
        .unwrap()
        .unwrap();
    assert_eq!(turned.image.width(), 400, "turned: as wide as asked");
    assert!(turned.image.height() < 400);

    let hits = block_on(find(&path, "VALERIE".into())).unwrap().unwrap();
    let pages: Vec<usize> = hits.iter().map(|h| h.page).collect();
    assert_eq!(pages, vec![0, 1]);
    let [l, t, r, b] = hits[0].boxes[0];
    // "Hello valerie" at 48 pt from (72, 680) on a 612×792 page: "valerie" is right of 72 pt
    assert!(l > 72.0 / 612.0 && r < 1.0 && l < r, "{l} {r}");
    assert!(t > 0.0 && t < (792.0 - 680.0) / 792.0 && b > t, "{t} {b}");
}
