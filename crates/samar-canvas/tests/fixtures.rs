//! Ukázkové soubory ve `fixtures/vault`: musí se otevřít a jde do nich kreslit (fáze 8).
//!
//! Soubory vznikly testem `regenerate_fixtures` (`cargo test -p samar-canvas --test fixtures --
//! --ignored`), ruční úpravy se tak neztratí jen když se generátor nespustí.
#![allow(clippy::expect_used, reason = "testy")]

use std::fs;
use std::path::{Path, PathBuf};

use samar_canvas::{
    CanvasDoc, DrawIoDoc, Drawing, ExcalidrawDoc, Geometry, Tool, is_drawio_path,
    is_excalidraw_path,
};
use serde_json::{Value, json};

fn vault() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault")
}

fn no_preview(_: &str) -> Option<String> {
    None
}

fn files_in(dir: &Path, wanted: fn(&str) -> bool) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| wanted(&n.to_string_lossy())))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

#[test]
fn eight_excalidraw_fixtures_open_and_can_be_drawn_on() {
    let files = files_in(&vault().join("Kresby"), is_excalidraw_path);
    assert_eq!(files.len(), 8, "{files:?}");
    for path in files {
        let text = fs::read_to_string(&path).expect("čitelný soubor");
        let markdown = path.to_string_lossy().ends_with(".md");
        let mut doc = ExcalidrawDoc::parse(&text, markdown)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let before = doc.scene(&no_preview).shapes.len();
        let name = path
            .file_name()
            .expect("název")
            .to_string_lossy()
            .into_owned();
        if !name.starts_with("Prázdná") {
            assert!(before > 0, "{name} je prázdná");
        }
        // Kreslení: tvar, šipka a text; po uložení se vše znovu otevře.
        doc.add(Tool::Rect, &[[5000.0, 5000.0], [5100.0, 5060.0]], "")
            .expect("obdélník");
        doc.add(Tool::Arrow, &[[5000.0, 5100.0], [5200.0, 5100.0]], "")
            .expect("šipka");
        doc.add(Tool::Text, &[[5000.0, 5200.0]], "Přidáno")
            .expect("text");
        let again = ExcalidrawDoc::parse(&doc.serialize(), markdown)
            .unwrap_or_else(|e| panic!("{name} po uložení: {e}"));
        assert_eq!(again.scene(&no_preview).shapes.len(), before + 3, "{name}");
    }
}

#[test]
fn canvas_and_drawio_fixtures_open() {
    let canvas = fs::read_to_string(vault().join("Plátno.canvas")).expect("plátno");
    let doc = CanvasDoc::parse(&canvas).expect("platné");
    assert!(doc.node_count() >= 5 && doc.edge_count() >= 3);
    let scene = doc.scene(&|path| Some(format!("náhled {path}")));
    assert!(scene.shapes.len() > doc.node_count());
    assert_eq!(
        CanvasDoc::parse(&doc.serialize())
            .expect("platné")
            .node_count(),
        doc.node_count()
    );

    let files = files_in(&vault().join("Kresby"), is_drawio_path);
    assert_eq!(files.len(), 2, "{files:?}");
    for path in files {
        let text = fs::read_to_string(&path).expect("čitelný soubor");
        let svg = path.to_string_lossy().ends_with(".svg");
        let mut diagram =
            DrawIoDoc::parse(&text, svg).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let before = diagram.scene(&no_preview).shapes.len();
        assert!(before >= 6, "{}", path.display());
        diagram.add(Tool::Rect, &[[900.0, 900.0], [1000.0, 960.0]], "Nový");
        let again = DrawIoDoc::parse(&diagram.serialize(), svg).expect("platné");
        assert_eq!(again.scene(&no_preview).shapes.len(), before + 2);
    }
}

// --- Generátor ---------------------------------------------------------------------------

fn element(kind: &str, id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({
        "id": id, "type": kind, "x": x, "y": y, "width": w, "height": h, "angle": 0,
        "strokeColor": "#1e1e1e", "backgroundColor": "transparent", "fillStyle": "solid",
        "strokeWidth": 2, "strokeStyle": "solid", "roughness": 1, "opacity": 100,
        "groupIds": [], "frameId": null, "roundness": null, "seed": 1, "version": 1,
        "versionNonce": 1, "isDeleted": false, "boundElements": null, "updated": 1,
        "link": null, "locked": false,
    })
}

fn put(mut value: Value, fields: Value) -> Value {
    if let (Some(target), Some(extra)) = (value.as_object_mut(), fields.as_object()) {
        for (k, v) in extra {
            target.insert(k.clone(), v.clone());
        }
    }
    value
}

fn boxed(id: &str, x: f64, y: f64, w: f64, h: f64, label: &str, fill: &str) -> Vec<Value> {
    let text_id = format!("{id}-t");
    vec![
        put(
            element("rectangle", id, x, y, w, h),
            json!({"backgroundColor": fill, "roundness": {"type": 3},
                   "boundElements": [{"type": "text", "id": text_id}]}),
        ),
        put(
            element(
                "text",
                &text_id,
                x + 12.0,
                y + h / 2.0 - 12.0,
                w - 24.0,
                25.0,
            ),
            json!({"text": label, "originalText": label, "fontSize": 20, "fontFamily": 5,
                   "textAlign": "center", "verticalAlign": "middle", "containerId": id,
                   "lineHeight": 1.25, "autoResize": true}),
        ),
    ]
}

fn label(id: &str, x: f64, y: f64, text: &str, size: f64) -> Value {
    put(
        element(
            "text",
            id,
            x,
            y,
            text.chars().count() as f64 * size * 0.6,
            size * 1.25,
        ),
        json!({"text": text, "originalText": text, "fontSize": size, "fontFamily": 5,
               "textAlign": "left", "verticalAlign": "top", "containerId": null,
               "lineHeight": 1.25, "autoResize": true}),
    )
}

fn arrow(
    id: &str,
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    from: Option<&str>,
    to: Option<&str>,
) -> Value {
    let binding = |target: Option<&str>| {
        target.map_or(
            Value::Null,
            |t| json!({"elementId": t, "focus": 0, "gap": 4}),
        )
    };
    put(
        element("arrow", id, x, y, dx.abs(), dy.abs()),
        json!({"points": [[0, 0], [dx, dy]], "startBinding": binding(from),
               "endBinding": binding(to), "startArrowhead": null, "endArrowhead": "arrow",
               "lastCommittedPoint": null, "roundness": {"type": 2}}),
    )
}

fn stroke(id: &str, x: f64, y: f64, points: &[[f64; 2]], color: &str) -> Value {
    put(
        element("freedraw", id, x, y, 100.0, 60.0),
        json!({"points": points, "strokeColor": color, "pressures": [], "simulatePressure": true,
               "lastCommittedPoint": null}),
    )
}

fn drawing(elements: Vec<Value>, background: &str) -> Value {
    json!({
        "type": "excalidraw", "version": 2, "source": "https://github.com/Luquas95/Samar",
        "elements": elements,
        "appState": {"gridSize": null, "viewBackgroundColor": background},
        "files": {},
    })
}

const HEAD: &str = "---\n\nexcalidraw-plugin: parsed\ntags: [excalidraw]\n\n---\n\
==⚠  Switch to EXCALIDRAW VIEW in the MORE OPTIONS menu of this document. ⚠== \
You can decompress Drawing data with the command palette: 'Decompress current Excalidraw file'. \
For more info check in plugin settings under 'Saving'\n\n\n# Excalidraw Data\n\n";

fn markdown(drawing: &Value, compressed: bool) -> String {
    let mut out = String::from(HEAD);
    out.push_str("## Text Elements\n");
    for element in drawing["elements"].as_array().into_iter().flatten() {
        if element["type"] == "text" {
            out.push_str(&format!(
                "{} ^{}\n\n",
                element["text"].as_str().unwrap_or_default(),
                element["id"].as_str().unwrap_or_default()
            ));
        }
    }
    out.push_str("%%\n## Drawing\n");
    let json = serde_json::to_string(drawing).expect("json");
    if compressed {
        let packed = lz_str::compress_to_base64(&json);
        let lines: Vec<&str> = packed
            .as_bytes()
            .chunks(256)
            .map(|c| std::str::from_utf8(c).expect("base64"))
            .collect();
        out.push_str(&format!(
            "```compressed-json\n{}\n```\n%%\n",
            lines.join("\n")
        ));
    } else {
        out.push_str(&format!("```json\n{json}\n```\n%%\n"));
    }
    out
}

fn architecture() -> Value {
    let mut e = Vec::new();
    e.push(label("title", 0.0, -70.0, "Architektura Samaru", 28.0));
    e.extend(boxed("ui", 0.0, 0.0, 200.0, 80.0, "UI (Iced)", "#a5d8ff"));
    e.extend(boxed("core", 320.0, 0.0, 200.0, 80.0, "Jádro", "#b2f2bb"));
    e.extend(boxed(
        "index",
        640.0,
        0.0,
        200.0,
        80.0,
        "Index (SQLite)",
        "#ffec99",
    ));
    e.extend(boxed(
        "md",
        320.0,
        160.0,
        200.0,
        80.0,
        "Soubory .md",
        "#ffc9c9",
    ));
    e.push(arrow(
        "a1",
        204.0,
        40.0,
        112.0,
        0.0,
        Some("ui"),
        Some("core"),
    ));
    e.push(arrow(
        "a2",
        524.0,
        40.0,
        112.0,
        0.0,
        Some("core"),
        Some("index"),
    ));
    e.push(arrow(
        "a3",
        420.0,
        84.0,
        0.0,
        72.0,
        Some("core"),
        Some("md"),
    ));
    e.push(label("note", 540.0, 180.0, "zdroj pravdy", 18.0));
    drawing(e, "#ffffff")
}

fn flowchart() -> Value {
    let mut e = Vec::new();
    e.extend(boxed("start", 100.0, 0.0, 160.0, 60.0, "Start", "#d0bfff"));
    e.push(put(
        element("diamond", "ok", 80.0, 120.0, 200.0, 120.0),
        json!({"backgroundColor": "#ffec99", "boundElements": [{"type": "text", "id": "ok-t"}]}),
    ));
    e.push(put(
        element("text", "ok-t", 120.0, 165.0, 120.0, 25.0),
        json!({"text": "Prošlo?", "originalText": "Prošlo?", "fontSize": 20, "fontFamily": 5,
               "textAlign": "center", "verticalAlign": "middle", "containerId": "ok",
               "lineHeight": 1.25}),
    ));
    e.extend(boxed("yes", 400.0, 150.0, 160.0, 60.0, "Hotovo", "#b2f2bb"));
    e.extend(boxed("no", 100.0, 320.0, 160.0, 60.0, "Opravit", "#ffc9c9"));
    e.push(arrow(
        "f1",
        180.0,
        64.0,
        0.0,
        52.0,
        Some("start"),
        Some("ok"),
    ));
    e.push(arrow(
        "f2",
        284.0,
        180.0,
        112.0,
        0.0,
        Some("ok"),
        Some("yes"),
    ));
    e.push(arrow("f3", 180.0, 244.0, 0.0, 72.0, Some("ok"), Some("no")));
    e.push(label("l1", 320.0, 150.0, "ano", 16.0));
    e.push(label("l2", 190.0, 270.0, "ne", 16.0));
    drawing(e, "#ffffff")
}

fn mind_map() -> Value {
    let mut e = vec![put(
        element("ellipse", "mid", 200.0, 120.0, 220.0, 110.0),
        json!({"backgroundColor": "#ffd8a8", "boundElements": [{"type": "text", "id": "mid-t"}]}),
    )];
    e.push(put(
        element("text", "mid-t", 240.0, 160.0, 140.0, 25.0),
        json!({"text": "Samar", "originalText": "Samar", "fontSize": 24, "fontFamily": 5,
               "textAlign": "center", "verticalAlign": "middle", "containerId": "mid",
               "lineHeight": 1.25}),
    ));
    let branches = [
        ("n1", "Editor", -40.0, -40.0, "#a5d8ff"),
        ("n2", "Index", 480.0, -40.0, "#b2f2bb"),
        ("n3", "Graf", -40.0, 300.0, "#ffec99"),
        ("n4", "Plátno", 480.0, 300.0, "#ffc9c9"),
    ];
    for (i, (id, text, x, y, fill)) in branches.iter().enumerate() {
        e.extend(boxed(id, *x, *y, 160.0, 60.0, text, fill));
        let (dx, dy) = (x + 80.0 - 310.0, y + 30.0 - 175.0);
        e.push(put(
            element("line", &format!("l{i}"), 310.0, 175.0, dx.abs(), dy.abs()),
            json!({"points": [[0, 0], [dx, dy]], "startBinding": null, "endBinding": null,
                   "startArrowhead": null, "endArrowhead": null, "lastCommittedPoint": null}),
        ));
    }
    drawing(e, "#ffffff")
}

fn sketch() -> Value {
    let wave: Vec<[f64; 2]> = (0..30)
        .map(|i| [f64::from(i) * 8.0, (f64::from(i) * 0.5).sin() * 30.0])
        .collect();
    let spiral: Vec<[f64; 2]> = (0..60)
        .map(|i| {
            let t = f64::from(i) * 0.3;
            [t.cos() * (5.0 + t * 4.0), t.sin() * (5.0 + t * 4.0)]
        })
        .collect();
    drawing(
        vec![
            label("t", 0.0, -60.0, "Skica od ruky", 28.0),
            stroke("s1", 0.0, 60.0, &wave, "#e03131"),
            stroke("s2", 340.0, 60.0, &spiral, "#1971c2"),
            stroke(
                "s3",
                0.0,
                200.0,
                &[[0.0, 0.0], [60.0, 50.0], [120.0, 0.0], [180.0, 50.0]],
                "#2f9e44",
            ),
        ],
        "#f8f9fa",
    )
}

fn floor_plan() -> Value {
    let mut e = vec![put(
        element("rectangle", "wall", 0.0, 0.0, 500.0, 320.0),
        json!({"strokeWidth": 4}),
    )];
    e.push(put(
        element("line", "split", 300.0, 0.0, 0.0, 320.0),
        json!({"points": [[0, 0], [0, 320]], "strokeStyle": "dashed", "startBinding": null,
               "endBinding": null, "startArrowhead": null, "endArrowhead": null,
               "lastCommittedPoint": null}),
    ));
    e.push(put(
        label("k", 80.0, 130.0, "Kuchyně", 24.0),
        json!({"angle": -0.2}),
    ));
    e.push(label("o", 350.0, 140.0, "Obývák", 24.0));
    e.extend(boxed("sofa", 330.0, 220.0, 140.0, 60.0, "Gauč", "#d0ebff"));
    drawing(e, "#ffffff")
}

fn timeline() -> Value {
    let mut e = vec![put(
        element("arrow", "axis", 0.0, 100.0, 700.0, 0.0),
        json!({"points": [[0, 0], [700, 0]], "startBinding": null, "endBinding": null,
               "startArrowhead": null, "endArrowhead": "arrow", "lastCommittedPoint": null}),
    )];
    for (i, (year, what)) in [("2024", "Nápad"), ("2025", "Jádro"), ("2026", "Plátno")]
        .iter()
        .enumerate()
    {
        let x = 100.0 + i as f64 * 220.0;
        e.push(put(
            element("ellipse", &format!("d{i}"), x, 90.0, 20.0, 20.0),
            json!({"backgroundColor": "#1971c2"}),
        ));
        e.push(label(&format!("y{i}"), x - 10.0, 120.0, year, 20.0));
        e.push(label(&format!("w{i}"), x - 10.0, 40.0, what, 20.0));
    }
    drawing(e, "#ffffff")
}

fn screens() -> Value {
    let mut e = vec![put(
        element("frame", "fr", 0.0, 0.0, 420.0, 300.0),
        json!({"name": "Domů"}),
    )];
    e.extend(boxed(
        "bar",
        20.0,
        20.0,
        380.0,
        40.0,
        "Panel nástrojů",
        "#e9ecef",
    ));
    e.push(put(
        element("image", "img", 20.0, 80.0, 180.0, 120.0),
        json!({"fileId": "chybí", "status": "pending", "scale": [1, 1]}),
    ));
    e.extend(boxed("btn", 220.0, 80.0, 180.0, 50.0, "Otevřít", "#b2f2bb"));
    drawing(e, "#ffffff")
}

fn write(relative: &str, text: &str) {
    let path = vault().join(relative);
    fs::create_dir_all(path.parent().expect("složka")).expect("složka");
    fs::write(path, text).expect("zápis");
}

#[test]
#[ignore = "přegeneruje soubory ve fixtures/vault/Kresby"]
fn regenerate_fixtures() {
    write(
        "Kresby/Architektura.excalidraw.md",
        &markdown(&architecture(), false),
    );
    write(
        "Kresby/Vývojový diagram.excalidraw.md",
        &markdown(&flowchart(), true),
    );
    write(
        "Kresby/Myšlenková mapa.excalidraw.md",
        &markdown(&mind_map(), true),
    );
    write("Kresby/Skica.excalidraw.md", &markdown(&sketch(), false));
    let pretty = |v: &Value| serde_json::to_string_pretty(v).expect("json") + "\n";
    write("Kresby/Plán místnosti.excalidraw", &pretty(&floor_plan()));
    write("Kresby/Časová osa.excalidraw", &pretty(&timeline()));
    write("Kresby/Obrazovky.excalidraw", &pretty(&screens()));
    write(
        "Kresby/Prázdná.excalidraw.md",
        &ExcalidrawDoc::empty(true).serialize(),
    );
    // Sanity: nic z generovaného nesmí být prázdné.
    let doc = ExcalidrawDoc::parse(&markdown(&architecture(), true), true).expect("platné");
    assert!(
        doc.scene(&no_preview)
            .shapes
            .iter()
            .any(|s| matches!(s.geometry, Geometry::Text { .. }))
    );
}
