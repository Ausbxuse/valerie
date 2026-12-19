//! pdfium (Chromium's PDF engine, `libpdfium.so` loaded at run time through pdfium-render) on the
//! one thread it may run on: page sizes, page renders in BGRA, and where a query's hits are.
//! Each call queues a job and answers on a oneshot; documents stay open, read into memory, until
//! the file changes.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::SystemTime;

use futures::channel::oneshot;
use image::RgbaImage;
use pdfium_render::prelude::*;

use super::layout::Rotation;
use super::pdf::Hit;
use super::recolor;
use super::tools;
use super::words::{PageWords, page_words};

/// Documents kept open.
const KEEP_DOCS: usize = 4;

type Job = Box<dyn FnOnce(&mut Worker) + Send>;
type Answer<T> = oneshot::Receiver<Result<T, String>>;
type DocKey = (PathBuf, Option<SystemTime>, u64);

struct Worker {
    lib: Result<&'static Pdfium, String>,
    docs: Vec<(DocKey, PdfDocument<'static>)>,
}

fn queue() -> &'static Sender<Job> {
    static QUEUE: OnceLock<Sender<Job>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("pdfium".into())
            .spawn(move || {
                let mut w = Worker {
                    lib: bind(),
                    docs: Vec::new(),
                };
                for job in rx {
                    job(&mut w);
                }
            });
        spawned.expect("start the pdfium thread");
        tx
    })
}

fn bind() -> Result<&'static Pdfium, String> {
    let bindings = match tools::pdfium() {
        Some(p) => Pdfium::bind_to_library(&p),
        None => Pdfium::bind_to_system_library(),
    };
    let bindings = bindings.map_err(|e| {
        format!("pdfium did not load ({e:?}): set VALERIE_BUILD_PDFIUM to libpdfium.so")
    })?;
    Ok(Box::leak(Box::new(Pdfium::new(bindings))))
}

impl Worker {
    fn doc(&mut self, path: &Path) -> Result<&PdfDocument<'static>, String> {
        let lib = *self.lib.as_ref().map_err(Clone::clone)?;
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        let key: DocKey = (path.to_path_buf(), meta.modified().ok(), meta.len());
        if let Some(i) = self.docs.iter().position(|(k, _)| *k == key) {
            let d = self.docs.remove(i);
            self.docs.push(d);
        } else {
            self.docs.retain(|(k, _)| k.0 != key.0);
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let doc = lib
                .load_pdf_from_byte_vec(bytes, None)
                .map_err(|e| format!("{e:?}"))?;
            self.docs.push((key, doc));
            if self.docs.len() > KEEP_DOCS {
                self.docs.remove(0);
            }
        }
        Ok(&self.docs.last().expect("just pushed").1)
    }
}

/// Runs `f` on the document at `path` on pdfium's thread.
fn call<T: Send + 'static>(
    path: &Path,
    f: impl FnOnce(&PdfDocument<'static>) -> Result<T, String> + Send + 'static,
) -> Answer<T> {
    let (tx, rx) = oneshot::channel();
    let path = path.to_path_buf();
    let job: Job = Box::new(move |w| {
        let _ = tx.send(w.doc(&path).and_then(f));
    });
    let _ = queue().send(job);
    rx
}

fn page<'a>(doc: &'a PdfDocument<'static>, i: usize) -> Result<PdfPage<'a>, String> {
    let page = doc.pages().get(i as PdfPageIndex);
    page.map_err(|e| format!("page {}: {e:?}", i + 1))
}

/// Every page's size in points, as shown (its /Rotate applied).
pub fn sizes(path: &Path) -> Answer<Vec<(f32, f32)>> {
    call(path, |doc| {
        let rects = doc.pages().page_sizes().map_err(|e| format!("{e:?}"))?;
        let sizes: Vec<_> = rects
            .iter()
            .map(|r| (r.width().value, r.height().value))
            .collect();
        if sizes.is_empty() || sizes.iter().any(|&(w, h)| w <= 0.0 || h <= 0.0) {
            return Err("no pages".into());
        }
        Ok(sizes)
    })
}

/// A render: `width × height` pixels in BGRA, as gpui's `RenderImage` takes them.
pub struct Bgra {
    pub image: RgbaImage,
}

/// Page `i` rendered `width` device px wide as shown, turned by `rot`, recoloured to `colours`
/// (ground, text) with its raster images spared.
pub fn render(
    path: &Path,
    i: usize,
    width: u32,
    rot: Rotation,
    colours: Option<([u8; 3], [u8; 3])>,
) -> Answer<Bgra> {
    call(path, move |doc| {
        let p = page(doc, i)?;
        let px = width.max(1) as Pixels;
        // the unturned page's side that ends up across
        let cfg = match rot.0 % 180 {
            90 => PdfRenderConfig::new().set_target_height(px),
            _ => PdfRenderConfig::new().set_target_width(px),
        };
        let cfg = cfg.render_form_data(true).set_reverse_byte_order(false);
        let bmp = p
            .render_with_config(&cfg)
            .map_err(|e| format!("page {}: {e:?}", i + 1))?;
        let (w, h) = (bmp.width() as u32, bmp.height() as u32);
        let mut raw = RgbaImage::from_raw(w, h, bmp.as_raw_bytes()).ok_or("a short render")?;
        if let Some((bg, fg)) = colours {
            let keep = recolor::keep_rects(&image_boxes(&p), w, h);
            recolor::recolor(&mut raw, bg, fg, &keep);
        }
        let image = match rot.0 % 360 {
            90 => image::imageops::rotate90(&raw),
            180 => image::imageops::rotate180(&raw),
            270 => image::imageops::rotate270(&raw),
            _ => raw,
        };
        Ok(Bgra { image })
    })
}

/// The page's raster images as boxes (fractions of the unturned page), hairlines and full-page
/// scans left out: what the recolour spares.
fn image_boxes(p: &PdfPage) -> Vec<[f32; 4]> {
    let (w, h) = (p.width().value.max(1.0), p.height().value.max(1.0));
    let images = p.objects().iter().filter(|o| o.as_image_object().is_some());
    let frac = |o: PdfPageObject| {
        let r = o.bounds().ok()?;
        let b = [r.left().value / w, 1.0 - r.top().value / h];
        let b = [b[0], b[1], r.right().value / w, 1.0 - r.bottom().value / h];
        let b = b.map(|v| v.clamp(0.0, 1.0));
        let area = (b[2] - b[0]) * (b[3] - b[1]);
        (area > 0.0005 && area < 0.95).then_some(b)
    };
    images.filter_map(frac).collect()
}

/// Every hit of `query` (case-insensitive) with the boxes it covers, in reading order.
pub fn find(path: &Path, query: String) -> Answer<Vec<Hit>> {
    call(path, move |doc| {
        let mut hits = Vec::new();
        for (i, p) in doc.pages().iter().enumerate() {
            let (w, h) = (p.width().value, p.height().value);
            let text = p.text().map_err(|e| format!("{e:?}"))?;
            let search = text.search(&query, &PdfSearchOptions::new());
            let search = search.map_err(|e| format!("{e:?}"))?;
            for segments in search.iter(PdfSearchDirection::SearchForward) {
                let boxes = segments.iter().map(|s| {
                    let r = s.bounds();
                    let (l, t) = (r.left().value / w, 1.0 - r.top().value / h);
                    [l, t, r.right().value / w, 1.0 - r.bottom().value / h]
                });
                hits.push(Hit {
                    page: i,
                    boxes: boxes.collect(),
                });
            }
        }
        Ok(hits)
    })
}

/// A PDF's outline entry (bookmark): its title, 0-based page and depth.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub page: usize,
    pub depth: u32,
}

/// The outline, depth first; an entry with no page in the document goes to the first, one with
/// no title is left out.
pub fn outline(path: &Path) -> Answer<Vec<OutlineItem>> {
    fn walk(b: Option<PdfBookmark<'_>>, depth: u32, out: &mut Vec<OutlineItem>) {
        let mut cur = b;
        while let Some(bm) = cur {
            let page = bm.destination().and_then(|d| d.page_index().ok());
            let words = bm.title().unwrap_or_default();
            let title = words.split_whitespace().collect::<Vec<_>>().join(" ");
            if !title.is_empty() {
                let page = page.and_then(|i| usize::try_from(i).ok()).unwrap_or(0);
                out.push(OutlineItem { title, page, depth });
            }
            walk(bm.first_child(), depth + 1, out);
            cur = bm.next_sibling();
        }
    }
    call(path, |doc| {
        let mut out = Vec::new();
        walk(doc.bookmarks().root(), 0, &mut out);
        Ok(out)
    })
}

/// Every page's words and lines.
pub fn words(path: &Path) -> Answer<Vec<PageWords>> {
    call(path, |doc| {
        doc.pages().iter().map(|p| page_words(&p)).collect()
    })
}

#[cfg(test)]
#[path = "pdfium_tests.rs"]
mod tests;
