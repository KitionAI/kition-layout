//! Source bytes belong to the asset store. Preview state never goes into the document.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_layout_engine::cmd::base64_encode;
use kition_layout_kit::LayoutDocument;
use kition_media_assembly::{MovieWriter, RawFrames};
use serde_json::json;
use std::io::Cursor;

#[test]
fn video_poster_and_preview_roundtrip() {
    let mut out = Cursor::new(Vec::new());
    let spec = RawFrames { size: [32, 24], fps: 2, count: 2, rgba: false, quality: 12 };
    let mut writer = MovieWriter::new(&mut out, &spec, None).unwrap();
    for value in [42, 198] {
        writer.push(&vec![value; 32 * 24 * 3]).unwrap();
    }
    writer.finish().unwrap();
    let clip = out.into_inner();
    let mut doc = LayoutDocument::create("Test.klayout", 612, 792).unwrap();
    let placed = doc.execute("file.place", json!({"name":"clip.mp4","base64":base64_encode(&clip),"x":72,"y":72})).unwrap();
    let asset = placed["asset"].as_u64().unwrap();
    let media = doc.execute("media.get", json!({"id":placed["id"]})).unwrap();
    assert_eq!(media["tracks"]["durationMs"], 1000);
    assert_eq!(media["tracks"]["video"]["width"], 32);
    let poster = doc.asset_bytes(media["poster"].as_u64().unwrap()).unwrap();
    let pixel = image::load_from_memory(&poster).unwrap().to_rgba8().get_pixel(3, 3).0;
    assert!(pixel[0].abs_diff(42) <= 3);
    let held = doc.held_assets().unwrap();
    assert!(held.iter().any(|(_, mime)| mime == "video/mp4"));
    assert!(held.iter().any(|(_, mime)| mime == "image/png"));
    let saved = doc.save(None).unwrap();
    let mut copy = LayoutDocument::open("Test.klayout", &saved).unwrap();
    for reference in copy.wanted_assets() {
        let bytes = doc.asset_bytes_of(&reference).unwrap().unwrap();
        assert!(copy.add_asset(&reference, &bytes).unwrap());
    }
    assert_eq!(copy.asset_bytes(asset).unwrap(), clip);
    let meta = copy.media_open(asset).unwrap();
    assert_eq!(meta["height"], 24);
    assert_eq!(meta["audio"], false);
    for (time, expected) in [(0., 42), (0.6, 198), (0.1, 42)] {
        let pixels = copy.media_frame(asset, time).unwrap();
        assert_eq!(pixels.len(), 32 * 24 * 4);
        assert!(pixels[0].abs_diff(expected) <= 3);
    }
    copy.media_close(asset);
    assert!(copy.media_frame(asset, 0.).is_err());
    assert!(!copy.dirty());
    assert_eq!(copy.save(None).unwrap(), saved);
}

#[test]
fn sound_preview_preserves_the_waveform() {
    let wav = kition_media_source::wav::write_wav16(&[0.25; 8000], 1, 8000);
    let mut doc = LayoutDocument::create("Sound.klayout", 612, 792).unwrap();
    let placed = doc.execute("file.place", json!({"name":"sound.wav","base64":base64_encode(&wav),"x":72,"y":72})).unwrap();
    let asset = placed["asset"].as_u64().unwrap();
    let meta = doc.media_open(asset).unwrap();
    assert_eq!(meta["audio"], true);
    assert_eq!(meta["width"], 0);
    let decoded = kition_media_playback::audio::decode(&doc.media_audio(asset).into()).unwrap();
    assert_eq!((decoded.rate, decoded.channels, decoded.frames()), (8000, 1, 8000));
    assert!(decoded.samples.iter().all(|x| (*x - 0.25).abs() < 0.001));
    assert!(doc.media_audio(asset).is_empty());
    assert!(doc.media_frame(asset, 0.).is_err());
}
