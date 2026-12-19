//! A video's subtitles, as iter-864's: a sidecar `.srt` / `.vtt` beside it (`clip.srt`, then
//! `clip.en.vtt` and the like), else the file's first text subtitle track (ffmpeg turns it into
//! SRT); its cues parsed once (SRT and WebVTT alike, `<i>` stretches kept as italic, other markup
//! dropped), the cue shown at a time.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::tools;

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// Each line's italic stretches (`<i>…</i>`, `{\i1}…{\i0}`) as byte ranges into it.
    pub italic: Vec<Vec<Range<usize>>>,
}

/// The cues, by start time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subs(pub Vec<Cue>);

impl Subs {
    /// The cue shown at `t`: the latest that started, if it has not ended.
    pub fn at(&self, t: f64) -> Option<&Cue> {
        let i = self.0.partition_point(|c| c.start <= t);
        self.0[..i].iter().rev().take(4).find(|c| t < c.end)
    }
}

/// `00:01:02,500`, `01:02.500` (VTT may leave out the hours), `1:02:03.5`.
fn timestamp(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let add = |t: Option<f64>, p: &&str| Some(t? * 60.0 + p.trim().parse::<f64>().ok()?);
    parts.iter().fold(Some(0.0), add)
}

/// Whether a tag's name turns italic on or off (`i`, `/i`, `\i1`, `\i0`).
fn italic_tag(close: char, name: &str) -> Option<bool> {
    match (close, name.trim().to_ascii_lowercase().as_str()) {
        ('>', "i") | ('}', "\\i1") => Some(true),
        ('>', "/i") | ('}', "\\i0") => Some(false),
        _ => None,
    }
}

/// A cue line without its markup and entities, and its italic byte ranges; `italic` carries over
/// from line to line (a tag opened on one line may close on the next).
fn plain(line: &str, italic: &mut bool) -> (String, Vec<Range<usize>>) {
    let mut runs: Vec<(String, bool)> = vec![(String::new(), *italic)];
    let mut tag: Option<(char, String)> = None;
    for ch in line.chars() {
        match (&mut tag, ch) {
            (None, '<') => tag = Some(('>', String::new())),
            (None, '{') => tag = Some(('}', String::new())),
            (Some((end, name)), c) if c == *end => {
                if let Some(on) = italic_tag(*end, name).filter(|on| on != italic) {
                    *italic = on;
                    runs.push((String::new(), on));
                }
                tag = None;
            }
            (Some((_, name)), c) => name.push(c),
            (None, c) => runs.last_mut().expect("a run").0.push(c),
        }
    }
    let decode = |s: &str| {
        let s = s
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&nbsp;", " ");
        s.replace("&amp;", "&")
    };
    let (mut out, mut ranges) = (String::new(), Vec::new());
    for (t, it) in runs {
        let (t, a) = (decode(&t), out.len());
        out.push_str(&t);
        if it && !t.is_empty() {
            ranges.push(a..out.len());
        }
    }
    let lead = out.len() - out.trim_start().len();
    let keep = out.trim().len();
    let shift = |r: Range<usize>| {
        let (a, b) = (
            r.start.saturating_sub(lead).min(keep),
            r.end.saturating_sub(lead).min(keep),
        );
        (a < b).then_some(a..b)
    };
    let ranges = ranges.into_iter().filter_map(shift).collect();
    (out[lead..lead + keep].to_string(), ranges)
}

/// SRT and WebVTT: blocks between blank lines, each a `start --> end` line then its text (a cue
/// number or id before it is skipped; VTT's header, NOTE and STYLE blocks have no arrow).
pub fn parse(text: &str) -> Subs {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some((a, b)) = lines.next().and_then(|t| t.split_once("-->")) else {
            continue;
        };
        // VTT's cue settings follow the end time
        let b = b.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (timestamp(a), timestamp(b)) else {
            continue;
        };
        let mut it = false;
        let lines = lines
            .map(|l| plain(l, &mut it))
            .filter(|(l, _)| !l.is_empty());
        let (body, italic): (Vec<String>, Vec<_>) = lines.unzip();
        if !body.is_empty() && end > start {
            let text = body.join("\n");
            cues.push(Cue {
                start,
                end,
                text,
                italic,
            });
        }
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    Subs(cues)
}

/// `clip.srt`, `clip.vtt`, then `clip.<lang>.srt` / `.vtt` (by name, so `en` before `fr`).
pub fn sidecar(video: &Path) -> Option<PathBuf> {
    let (dir, stem) = (video.parent()?, video.file_stem()?.to_string_lossy());
    let exact = ["srt", "vtt"].map(|e| dir.join(format!("{stem}.{e}")));
    if let Some(p) = exact.into_iter().find(|p| p.is_file()) {
        return Some(p);
    }
    let prefix = format!("{stem}.");
    let mut tagged: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.unwrap_or_default();
            name.starts_with(&prefix) && (name.ends_with(".srt") || name.ends_with(".vtt"))
        })
        .collect();
    tagged.sort();
    tagged.into_iter().next()
}

/// The first text subtitle track inside `video` as SRT (none without one, or for a picture
/// format such as PGS that ffmpeg cannot turn into text).
fn embedded(video: &Path) -> Option<String> {
    let probe = Command::new(tools::ffprobe())
        .args(["-v", "error", "-select_streams", "s", "-show_entries"])
        .args(["stream=codec_name", "-of", "csv=p=0"])
        .arg(video)
        .output()
        .ok()?;
    let codecs = String::from_utf8_lossy(&probe.stdout);
    let text = ["subrip", "srt", "ass", "ssa", "webvtt", "mov_text", "text"];
    let k = codecs.lines().position(|c| text.contains(&c.trim()))?;
    let srt = Command::new(tools::ffmpeg())
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(video)
        .args(["-map", &format!("0:s:{k}"), "-f", "srt", "pipe:1"])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&srt.stdout).into_owned())
}

/// The video's cues, the sidecar's first, else its own track's (off the UI thread: ffmpeg may
/// run).
pub fn load(video: &Path) -> Option<Subs> {
    let side = sidecar(video).and_then(|p| std::fs::read(p).ok());
    let side = side.map(|b| parse(&String::from_utf8_lossy(&b)));
    let found = side.filter(|s| !s.0.is_empty());
    found
        .or_else(|| Some(parse(&embedded(video)?)))
        .filter(|s| !s.0.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_and_vtt() {
        let srt = "1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i> &amp; bye\r\n\r\n2\n00:00:03,000 --> 00:00:04,000\nTwo\nlines\n";
        let s = parse(srt);
        assert_eq!(s.0.len(), 2);
        assert_eq!(s.0[0].text, "Hello & bye");
        assert_eq!(s.0[0].italic, vec![vec![0..5]]);
        assert_eq!((s.0[0].start, s.0[0].end), (1.0, 2.5));
        assert_eq!(s.0[1].text, "Two\nlines");
        let vtt = "WEBVTT\n\nNOTE x\n\ncue-1\n01:02.500 --> 01:04.000 line:0\n{\\an8}Top\n";
        let v = parse(vtt);
        assert_eq!((v.0[0].start, v.0[0].text.as_str()), (62.5, "Top"));
    }

    #[test]
    fn the_cue_at_a_time() {
        let s = parse("00:00:01,000 --> 00:00:02,000\na\n\n00:00:05,000 --> 00:00:06,000\nb\n");
        let at = |t| s.at(t).map(|c| c.text.as_str());
        assert_eq!(
            (at(0.5), at(1.5), at(3.0), at(5.5)),
            (None, Some("a"), None, Some("b"))
        );
    }
}
