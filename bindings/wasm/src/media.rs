//! A single short preview per open document. Only the preview clock advances.
//! All source decoding goes through the same readers as the native kit.
use kition_media_playback::{Bytes, VideoClock, audio, probe};
use serde_json::{Value, json};

use crate::LayoutDocument;

pub(crate) struct Preview {
    asset: u64,
    video: Option<VideoClock>,
    sound: Vec<u8>,
}

impl LayoutDocument {
    fn media_source(&self, asset: u64) -> Result<Bytes, String> {
        let state = self.active()?;
        let item = state.doc.assets.get(&kition_layout_doc::AssetId(asset)).ok_or("missing media")?;
        if kition_layout_doc::media_kind(&item.mime).is_none() || item.data.is_empty() || item.data.len() > 64 << 20 {
            return Err("choose a video or audio file up to 64 MiB".into());
        }
        Ok(item.data.clone())
    }

    /// Replace the preview, keeping only the decoder and a bounded sound track.
    pub fn media_open(&mut self, asset: u64) -> Result<Value, String> {
        self.media = None;
        let bytes = self.media_source(asset)?;
        let info = probe(&bytes).map_err(|e| e.to_string())?;
        if info.duration_ms == 0 || info.duration_ms > 120_000 {
            return Err("preview needs a known duration up to two minutes".into());
        }
        let mut video = if info.video.is_some() { Some(VideoClock::open(bytes.clone()).map_err(|e| e.to_string())?) } else { None };
        let (width, height) = if let Some(clock) = &mut video {
            let f = clock.at(0.).map_err(|e| e.to_string())?;
            (f.width, f.height)
        } else {
            (0, 0)
        };
        let sound = if let Some(a) = &info.audio {
            if a.channels > 2 || a.sample_rate > 96_000 {
                return Err("preview supports mono and stereo up to 96 kHz".into());
            }
            let pcm = audio::decode(&bytes).map_err(|e| e.to_string())?;
            if pcm.frames() == 0 || pcm.duration() > 121.0 {
                return Err("invalid preview length".into());
            }
            kition_media_source::wav::write_wav16(&pcm.samples, pcm.channels, pcm.rate)
        } else {
            Vec::new()
        };
        if video.is_none() && sound.is_empty() {
            return Err("no playable track".into());
        }
        let meta = json!({"width":width, "height":height, "duration": info.duration(), "audio":!sound.is_empty()});
        self.media = Some(Preview { asset, video, sound });
        Ok(meta)
    }

    /// Transfer the decoded audio once for the host's sound output.
    pub fn media_audio(&mut self, asset: u64) -> Vec<u8> {
        self.media.as_mut().filter(|p| p.asset == asset).map(|p| std::mem::take(&mut p.sound)).unwrap_or_default()
    }

    /// Straight RGBA at the requested display time.
    pub fn media_frame(&mut self, asset: u64, time: f64) -> Result<Vec<u8>, String> {
        let clock = self.media.as_mut().filter(|p| p.asset == asset).and_then(|p| p.video.as_mut()).ok_or("no active video")?;
        Ok(clock.at(time).map_err(|e| e.to_string())?.rgba.clone())
    }

    pub fn media_close(&mut self, asset: u64) {
        if self.media.as_ref().is_some_and(|p| p.asset == asset) {
            self.media = None;
        }
    }
}
