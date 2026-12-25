//! The page has the kit's fonts as files (engine contract E9c): a layout is drawn as with every one
//! of them in memory, reads only those its text is set in, and is laid out once. A test binary of its
//! own, in one test: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use kition_kit::KitDocument;
use kition_layout_engine::cmd::base64_encode;
use kition_layout_fonts::PACKAGE;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for LayoutDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    LayoutDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

/// The bytes of a file the kit brings, from the repository or its kition-resources checkout.
fn read(file: &str) -> Option<Vec<u8>> {
    let files = kition_resources::RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    files.read(&format!("{}/{file}", kition_kit::resources::FONTS)).ok()
}

/// Gives the engine what it asks for until it needs nothing new, as the editor does before it shows
/// a layout. Answers the files it read, in order.
fn settle(doc: &LayoutDocument) -> Vec<String> {
    let mut given = Vec::new();
    loop {
        let files = doc.fonts_wanted();
        if files.is_empty() {
            return given;
        }
        for file in files {
            assert!(give_font(&file, read(&file).unwrap()), "{file}");
            given.push(file);
        }
    }
}

fn run(doc: &mut LayoutDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A layout with one frame for each `(attributes, text)`, saved and opened again.
fn layout(frames: &[(Value, &str)]) -> LayoutDocument {
    let mut doc = LayoutDocument::create("Fonts.klayout", 612, 792).unwrap();
    for (at, (attrs, text)) in frames.iter().enumerate() {
        let frame = json!({ "x": 72, "y": 40 + 100 * at, "width": 460, "height": 90 });
        let story = run(&mut doc, "frame.add", json!({ "frame": frame, "content": "text", "text": text }))["story"].clone();
        run(&mut doc, "text.select", json!({ "story": story, "anchor": 0, "focus": text.len() }));
        run(&mut doc, "text.char", json!({ "attrs": attrs }));
    }
    run(&mut doc, "edit.deselectAll", json!({}));
    let bytes = doc.save(None).unwrap();
    LayoutDocument::open("Fonts.klayout", &bytes).unwrap()
}

/// The page's top as the editor draws it.
fn drawn(doc: &LayoutDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 2.0, 1200, 1500).unwrap()
}

fn compositions() -> u64 {
    kition_layout_engine::compose::compositions_on_this_thread()
}

#[test]
fn a_layout_reads_the_fonts_its_text_is_set_in_and_looks_as_with_all_of_them() {
    if read("lora/Lora-Variable.ttf").is_none() {
        eprintln!("skipped: no kition-resources checkout next to the repository");
        return;
    }
    kition_layout_fonts::fonts_from_package();
    // A layout without text: the font the first words typed into it are set in.
    let empty = LayoutDocument::create("Empty.klayout", 612, 792).unwrap();
    assert_eq!(empty.fonts_wanted(), ["source-serif-4/SourceSerif4-Regular.ttf"]);

    // Listing the fonts reads none.
    let mut lists = LayoutDocument::create("Lists.klayout", 612, 792).unwrap();
    let families = run(&mut lists, "font.families", json!({}));
    let all = [
        "BIZ UDMincho",
        "BIZ UDPGothic",
        "Bricolage Grotesque",
        "Droid Sans Fallback",
        "Inter",
        "JetBrains Mono",
        "Lora",
        "NanumGothic",
        "Shippori Mincho",
        "Source Sans 3",
        "Source Serif 4",
    ];
    assert_eq!(families, json!(all));
    let styles = run(&mut lists, "font.families", json!({ "fontFamily": "Lora" }));
    assert_eq!(styles["fontStyles"], json!(["Regular", "Medium", "SemiBold", "Bold"]));

    // The files of the text, found before it is laid out, and laid out once.
    let frames = [
        (json!({ "fontStyle": "Bold" }), "Quarterly report"),
        (json!({ "fontFamily": "Lora", "fontStyle": "SemiBold" }), "Results 中文 1/3"),
        (json!({ "fontFamily": "Source Sans 3" }), "The face that is always here"),
    ];
    let report = layout(&frames);
    let before = compositions();
    assert_eq!(
        report.fonts_wanted(),
        [
            "source-serif-4/SourceSerif4-Regular.ttf",
            "source-serif-4/SourceSerif4-Bold.ttf",
            "droid-sans-fallback/DroidSansFallbackFull.ttf",
            "lora/Lora-Variable.ttf"
        ]
    );
    assert_eq!(compositions(), before, "nothing is laid out to find them out");
    assert_eq!(settle(&report).len(), 4);
    let picture = drawn(&report);
    report.inspect().unwrap();
    assert_eq!(compositions() - before, frames.len() as u64, "each story once");
    assert!(report.fonts_wanted().is_empty());

    // Korean text asks for its font, and an open layout is drawn again with it.
    let korean = layout(&[(json!({}), "안녕하세요")]);
    let waiting = drawn(&korean);
    assert_eq!(korean.fonts_wanted(), ["nanum-gothic/NanumGothic-Regular.ttf"]);
    settle(&korean);
    assert!(drawn(&korean) != waiting);

    // Text a command sets, and the equation whose size it stores, need their fonts while it runs.
    let mut doc = LayoutDocument::create("Commands.klayout", 612, 792).unwrap();
    assert!(settle(&doc).is_empty());
    let insert = json!({ "frame": { "x": 72, "y": 72, "width": 200, "height": 50 }, "content": "text", "text": "x", "fontFamily": "Inter", "fontStyle": "Medium" });
    let uses = doc.command_fonts("frame.add", &insert);
    assert_eq!((uses.len(), uses[0].font_family.as_str(), uses[0].weight), (1, "Inter", Some(500)));
    assert_eq!(settle(&doc), ["inter-static/Inter-Medium.ttf"]);
    assert!(doc.command_fonts("math.insert", &json!({ "latex": "x^2 + 1" })).is_empty());
    assert_eq!(settle(&doc), ["source-serif-4/SourceSerif4-It.ttf"], "its letters are italic, its digits upright");
    doc.command_fonts("object.altText", &json!({ "text": "ありがとう Ω" }));
    assert!(settle(&doc).is_empty());

    // An SVG picture's text: the fonts it names, and one for what they lack.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="80"><text x="10" y="40" font-size="24" font-family="JetBrains Mono">let x = 1</text><text x="10" y="70" font-size="24" font-family="Inter" font-weight="600">안녕 A</text></svg>"#;
    run(&mut doc, "file.place", json!({ "base64": base64_encode(svg.as_bytes()), "name": "label.svg", "x": 72, "y": 200 }));
    let placed = LayoutDocument::open("Placed.klayout", &doc.save(None).unwrap()).unwrap();
    assert_eq!(settle(&placed), ["inter-static/Inter-SemiBold.ttf", "jetbrains-mono-static/JetBrainsMono-Regular.ttf"]);
    let label = drawn(&placed);

    // The files that are left change nothing: a layout looks the same whichever came first.
    let rest: Vec<&str> = PACKAGE.iter().map(|font| font.file).collect();
    // One that cannot be read leaves its text to the font everything falls back to.
    let grotesque = layout(&[(json!({ "fontFamily": "Bricolage Grotesque" }), "Harvest")]);
    assert_eq!(grotesque.fonts_wanted(), ["bricolage-grotesque/BricolageGrotesque-Variable.ttf"]);
    assert!(!give_font("bricolage-grotesque/BricolageGrotesque-Variable.ttf", Vec::new()));
    assert!(grotesque.fonts_wanted().is_empty());
    let sans = layout(&[(json!({ "fontFamily": "Source Sans 3" }), "Harvest")]);
    assert!(settle(&sans).is_empty());
    assert!(drawn(&grotesque) != drawn(&empty));
    for file in rest {
        give_font(file, read(file).unwrap());
    }
    assert!(drawn(&report) == picture, "the report");
    assert!(drawn(&placed) == label, "the picture");
}
