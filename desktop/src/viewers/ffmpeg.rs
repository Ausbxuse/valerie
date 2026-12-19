//! ffmpeg and ffprobe for the video viewer: what a video is, its frames from a time on as raw
//! BGRA at the shown size (`ffmpeg -ss T -i f -an -vf scale=W:H -pix_fmt bgra -f rawvideo -`),
//! and one still frame. A running decode ends when its [`Frames`] is dropped.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use super::tools;
use super::video::{VideoInfo, parse_probe};

/// Asks ffprobe about the first video stream, every stream's type and the length.
pub fn probe(path: &Path) -> Result<VideoInfo, String> {
    parse_probe(&probed(path)?)
}

/// A recording's length (s), as `probe` reads it; none when ffprobe gives none.
pub fn length(path: &Path) -> Option<f64> {
    let out = probed(path).ok()?;
    let lengths = out.lines().filter_map(|l| l.strip_prefix("duration="));
    let longest = lengths
        .filter_map(|d| d.trim().parse::<f64>().ok())
        .fold(0.0, f64::max);
    (longest > 0.0).then_some(longest)
}

fn probed(path: &Path) -> Result<String, String> {
    let out = Command::new(tools::ffprobe())
        .args(["-v", "error", "-show_entries"])
        .arg("stream=codec_type,width,height,avg_frame_rate,r_frame_rate:format=duration")
        .args(["-of", "default=nw=1"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("ffprobe: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn spawn(
    path: &Path,
    start: f64,
    (w, h): (u32, u32),
    frames: Option<u32>,
) -> Result<Child, String> {
    let mut c = Command::new(tools::ffmpeg());
    crate::child::dies_with_app(&mut c)
        .args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}")])
        .arg("-i")
        .arg(path);
    if let Some(n) = frames {
        c.args(["-frames:v", &n.to_string()]);
    }
    let scale = format!("scale={w}:{h}:flags=bicubic");
    c.args([
        "-an", "-sn", "-dn", "-vf", &scale, "-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1",
    ]);
    let child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    child.map_err(|e| format!("ffmpeg: {e}"))
}

/// A running decode: its frames arrive on `rx`, two at most waiting, so a slow view holds
/// ffmpeg back. Dropping it ends ffmpeg.
pub struct Frames {
    child: Child,
    pub rx: async_channel::Receiver<Vec<u8>>,
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Frames from `start` on, `size` px each.
pub fn frames(path: &Path, start: f64, size: (u32, u32)) -> Result<Frames, String> {
    let mut child = spawn(path, start, size, None)?;
    let mut out = child.stdout.take().ok_or("ffmpeg gave no output")?;
    let (tx, rx) = async_channel::bounded(2);
    let bytes = (size.0 * size.1 * 4) as usize;
    let pump = move || loop {
        let mut buf = vec![0u8; bytes];
        if out.read_exact(&mut buf).is_err() || tx.send_blocking(buf).is_err() {
            break;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("video frames".into())
        .spawn(pump);
    spawned.map_err(|e| e.to_string())?;
    Ok(Frames { child, rx })
}

/// One frame at `t`, `size` px, BGRA.
pub fn still(path: &Path, t: f64, size: (u32, u32)) -> Result<Vec<u8>, String> {
    let mut child = spawn(path, t, size, Some(1))?;
    let mut buf = vec![0u8; (size.0 * size.1 * 4) as usize];
    let read = child.stdout.take().ok_or("no output")?.read_exact(&mut buf);
    let _ = child.kill();
    let _ = child.wait();
    read.map_err(|_| format!("no frame at {t:.1} s"))?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::{frames, probe, still};
    use crate::viewers::tools;
    use std::path::Path;
    use std::process::Command;

    /// A one-second test pattern with a tone, made by ffmpeg itself.
    #[test]
    fn probe_stills_and_frames() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/viewers-shots");
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mkv");
        let made = Command::new(tools::ffmpeg())
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=160x120:rate=10",
            ])
            .args(["-f", "lavfi", "-i", "sine", "-t", "1", "-c:a", "flac"])
            .arg(&clip)
            .status()
            .expect("ffmpeg runs");
        assert!(made.success());
        let info = probe(&clip).expect("probe");
        assert_eq!((info.size, info.fps, info.audio), ((160, 120), 10.0, true));
        assert!((info.duration - 1.0).abs() < 0.1, "{}", info.duration);
        let frame = still(&clip, 0.5, (80, 60)).expect("a still");
        assert_eq!(frame.len(), 80 * 60 * 4);
        let f = frames(&clip, 0.0, (80, 60)).expect("frames");
        let n = std::iter::from_fn(|| f.rx.recv_blocking().ok()).count();
        assert_eq!(n, 10, "a second at 10 fps");
    }
}
