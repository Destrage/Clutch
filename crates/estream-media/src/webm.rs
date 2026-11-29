//! Videos for browser pages: the embedded browser plays WebM (VP9, VP8, AV1) but not the
//! H.264 inside most MP4 files, so those are converted once to a silent WebM.

use crate::MediaError;
use crate::ffmpeg::{
    self, Dictionary, Rational as FfRational, codec, format, frame, media, software,
};
use std::path::Path;

/// Videos wider than this are scaled down (overlays rarely need more).
const MAX_WIDTH: u32 = 1920;

/// Whether the browser plays `path` as it is.
pub fn browser_plays(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("webm"))
}

/// The first WebM video encoder in this FFmpeg build, with its options.
fn webm_encoder() -> Option<(ffmpeg::Codec, Dictionary<'static>, usize)> {
    let mut d = Dictionary::new();
    if let Some(c) = ffmpeg::encoder::find_by_name("libvpx-vp9") {
        d.set("deadline", "good");
        d.set("cpu-used", "5");
        d.set("row-mt", "1");
        d.set("crf", "32");
        return Some((c, d, 0));
    }
    if let Some(c) = ffmpeg::encoder::find_by_name("libvpx") {
        d.set("deadline", "good");
        d.set("cpu-used", "5");
        d.set("crf", "10");
        return Some((c, d, 4_000_000));
    }
    if let Some(c) = ffmpeg::encoder::find_by_name("libsvtav1") {
        d.set("preset", "10");
        d.set("crf", "35");
        return Some((c, d, 0));
    }
    None
}

/// Converts the video of `input` to a silent WebM at `output` (written to a temporary file
/// first, so `output` only appears complete).
pub fn to_webm(input: &Path, output: &Path) -> Result<(), MediaError> {
    crate::init();
    let temp = output.with_extension("part.webm");
    let result = convert(input, &temp);
    match result {
        Ok(()) => std::fs::rename(&temp, output).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            MediaError::Io(e.to_string())
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

fn convert(input: &Path, temp: &Path) -> Result<(), MediaError> {
    let mut ictx = ffmpeg::format::input(input)?;
    let stream = ictx
        .streams()
        .best(media::Type::Video)
        .ok_or_else(|| MediaError::Io("this file has no video".into()))?;
    let index = stream.index();
    let in_tb = stream.time_base();
    let rate = stream.avg_frame_rate();
    let mut decoder = codec::context::Context::from_parameters(stream.parameters())?
        .decoder()
        .video()?;
    let (sw, sh) = (decoder.width().max(2), decoder.height().max(2));
    let width = sw.clamp(2, MAX_WIDTH) & !1;
    let height = ((sh as u64 * width as u64 / sw as u64) as u32).max(2) & !1;

    let (codec, options, bitrate) = webm_encoder().ok_or_else(|| {
        MediaError::NoEncoder("no WebM video encoder in this FFmpeg build".into())
    })?;
    if let Some(dir) = temp.parent() {
        std::fs::create_dir_all(dir).map_err(|e| MediaError::Io(e.to_string()))?;
    }
    let mut octx = ffmpeg::format::output_as(temp, "webm")?;
    let global = octx
        .format()
        .flags()
        .contains(format::flag::Flags::GLOBAL_HEADER);
    let mut enc = codec::context::Context::new_with_codec(codec)
        .encoder()
        .video()?;
    let pixel = format::Pixel::YUV420P;
    // Milliseconds: every source time base maps onto it without drift that matters.
    let enc_tb = FfRational(1, 1000);
    enc.set_width(width);
    enc.set_height(height);
    enc.set_format(pixel);
    enc.set_time_base(enc_tb);
    if rate.0 > 0 && rate.1 > 0 {
        enc.set_frame_rate(Some(rate));
    }
    enc.set_bit_rate(bitrate);
    enc.set_max_b_frames(0);
    if global {
        enc.set_flags(codec::Flags::GLOBAL_HEADER);
    }
    let mut encoder = enc.open_as_with(codec, options)?;
    {
        let mut ost = octx.add_stream(codec)?;
        ost.set_parameters(&encoder);
        ost.set_time_base(enc_tb);
    }
    octx.write_header()?;
    let out_tb = octx.stream(0).map(|s| s.time_base()).unwrap_or(enc_tb);

    let mut scaler: Option<software::scaling::Context> = None;
    let mut decoded = frame::Video::empty();
    let mut scaled = frame::Video::empty();
    let mut packet = ffmpeg::Packet::empty();
    let mut last = -1i64;
    let mut first: Option<i64> = None;

    let write = |encoder: &mut ffmpeg::encoder::Video,
                 octx: &mut format::context::Output|
     -> Result<(), MediaError> {
        let mut out = ffmpeg::Packet::empty();
        while encoder.receive_packet(&mut out).is_ok() {
            out.set_stream(0);
            out.rescale_ts(enc_tb, out_tb);
            out.write_interleaved(octx)?;
        }
        Ok(())
    };
    let mut drain = |decoder: &mut ffmpeg::decoder::Video,
                     encoder: &mut ffmpeg::encoder::Video,
                     octx: &mut format::context::Output|
     -> Result<(), MediaError> {
        while decoder.receive_frame(&mut decoded).is_ok() {
            let Some(ts) = decoded.timestamp().or(decoded.pts()) else {
                continue;
            };
            let t0 = *first.get_or_insert(ts);
            let ms = (ts - t0) * 1000 * in_tb.0 as i64 / in_tb.1.max(1) as i64;
            if ms <= last {
                continue;
            }
            last = ms;
            let s = match &mut scaler {
                Some(s) => s,
                None => scaler.insert(software::scaling::Context::get(
                    decoded.format(),
                    decoded.width(),
                    decoded.height(),
                    pixel,
                    width,
                    height,
                    software::scaling::Flags::BILINEAR,
                )?),
            };
            s.run(&decoded, &mut scaled)?;
            scaled.set_pts(Some(ms));
            encoder.send_frame(&scaled)?;
            write(encoder, octx)?;
        }
        Ok(())
    };
    loop {
        match packet.read(&mut ictx) {
            Ok(()) if packet.stream() == index => {
                let _ = decoder.send_packet(&packet);
                drain(&mut decoder, &mut encoder, &mut octx)?;
            }
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => {
                let _ = decoder.send_eof();
                drain(&mut decoder, &mut encoder, &mut octx)?;
                break;
            }
            Err(e) => return Err(e.into()),
        }
    }
    drop(drain);
    if last < 0 {
        return Err(MediaError::Io("no video frames to convert".into()));
    }
    encoder.send_eof()?;
    write(&mut encoder, &mut octx)?;
    octx.write_trailer()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_webm_plays_as_it_is() {
        assert!(browser_plays(Path::new("C:/fx/a.WEBM")));
        assert!(!browser_plays(Path::new("C:/fx/a.mp4")));
    }

    /// Converts the video named by `CLUTCH_WEBM_SAMPLE` (skipped without one).
    #[test]
    fn converts_a_sample_video() {
        let Ok(sample) = std::env::var("CLUTCH_WEBM_SAMPLE") else {
            return;
        };
        let out = std::env::temp_dir().join("clutch-webm-test.webm");
        let _ = std::fs::remove_file(&out);
        to_webm(Path::new(&sample), &out).unwrap();
        crate::init();
        let ictx = ffmpeg::format::input(&out).unwrap();
        assert!(ictx.streams().best(media::Type::Video).is_some());
        assert!(ictx.duration() > 0);
    }
}
