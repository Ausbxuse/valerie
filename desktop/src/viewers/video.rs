//! What ffprobe says of a video (size, frame rate, length, whether it has sound), and its times
//! as the header shows them.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoInfo {
    pub size: (u32, u32),
    pub fps: f64,
    pub duration: f64,
    pub audio: bool,
}

fn rate(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let (a, b) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    (a > 0.0 && b > 0.0).then_some(a / b)
}

/// `ffprobe -show_entries stream=codec_type,width,height,avg_frame_rate,r_frame_rate:
/// format=duration -of default=nw=1` output.
pub fn parse_probe(out: &str) -> Result<VideoInfo, String> {
    let mut v = VideoInfo::default();
    let (mut avg, mut r) = (None, None);
    for line in out.lines() {
        let Some((k, val)) = line.split_once('=') else {
            continue;
        };
        let val = val.trim();
        match k.trim() {
            "codec_type" if val == "audio" => v.audio = true,
            "width" if v.size.0 == 0 => v.size.0 = val.parse().unwrap_or(0),
            "height" if v.size.1 == 0 => v.size.1 = val.parse().unwrap_or(0),
            "avg_frame_rate" => avg = avg.or(rate(val)),
            "r_frame_rate" => r = r.or(rate(val)),
            "duration" => {
                if let Ok(d) = val.parse::<f64>() {
                    v.duration = v.duration.max(d);
                }
            }
            _ => {}
        }
    }
    v.fps = avg
        .or(r)
        .filter(|f| *f > 0.5 && *f < 1000.0)
        .unwrap_or(30.0);
    if v.size.0 == 0 || v.size.1 == 0 {
        return Err("no video stream".into());
    }
    Ok(v)
}

/// `1:05`, `1:02:03`.
pub fn fmt_time(t: f64) -> String {
    let t = t.max(0.0) as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::{fmt_time, parse_probe};

    #[test]
    fn probe_output() {
        let out = "codec_type=video\nwidth=1280\nheight=720\nr_frame_rate=30000/1001\n\
                   avg_frame_rate=30000/1001\ncodec_type=audio\nr_frame_rate=0/0\n\
                   avg_frame_rate=0/0\nduration=12.512000\n";
        let v = parse_probe(out).unwrap();
        assert_eq!(v.size, (1280, 720));
        assert!((v.fps - 29.97).abs() < 0.01);
        assert_eq!((v.duration, v.audio), (12.512, true));
        let silent = parse_probe("codec_type=video\nwidth=2\nheight=2\navg_frame_rate=0/0\n");
        assert_eq!(silent.map(|v| (v.fps, v.audio)), Ok((30.0, false)));
        assert!(parse_probe("codec_type=audio\nduration=3\n").is_err());
    }

    #[test]
    fn times() {
        let check = [
            (0.0, "0:00"),
            (65.4, "1:05"),
            (3723.0, "1:02:03"),
            (-1.0, "0:00"),
        ];
        for (t, want) in check {
            assert_eq!(fmt_time(t), want);
        }
    }
}
