//! Adapter for metadata inside `3D/3dmodel.model` — the only place Cura
//! stores settings, and the `Application` marker for every slicer.
//!
//! 3MF core places `<metadata name="...">` elements before `<resources>`;
//! the reader streams events and stops as soon as the mesh section begins,
//! so large model files are never fully parsed.

use std::io::BufRead;

use quick_xml::events::Event;
use quick_xml::Reader;

/// Information found in the root model file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelMeta {
    /// e.g. `BambuStudio 1.9.0`, `PrusaSlicer 2.7.4`, `Cura 5.6.0`.
    pub application: Option<String>,
    /// Printer name if the slicer stored one as metadata.
    pub printer: Option<String>,
}

/// Stream the model file's metadata section.
pub fn parse<R: BufRead>(reader: R) -> ModelMeta {
    let mut xml = Reader::from_reader(reader);
    xml.config_mut().trim_text(true);

    let mut meta = ModelMeta::default();
    let mut current_name: Option<String> = None;
    let mut buf: Vec<u8> = Vec::new();

    loop {
        let event = match xml.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Ok(e) => e,
            Err(_) => break, // truncated/odd XML → take what we have
        };

        match event {
            Event::Start(ref e) => match e.name().as_ref() {
                "metadata" => {
                    current_name = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == "name")
                        .map(|a| a.value.to_string());
                }
                // Metadata section is over; meshes can be huge — stop here.
                "resources" | "mesh" => break,
                _ => {}
            },
            Event::Empty(ref e) if e.name().as_ref() == "metadata" => {
                // Self-closing metadata carries its value in an attribute.
                if let (Some(name), Some(value)) = (
                    e.attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == "name")
                        .map(|a| a.value.to_string()),
                    e.attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == "content")
                        .map(|a| a.value.to_string()),
                ) {
                    store(&mut meta, &name, &value);
                }
            }
            Event::End(ref e) if e.name().as_ref() == "metadata" => {
                current_name = None;
            }
            Event::Text(ref t) => {
                if let Some(name) = current_name.take() {
                    let value = t.as_ref().to_string();
                    store(&mut meta, &name, &value);
                }
            }
            _ => {}
        }
        buf.clear();
    }

    meta
}

fn store(meta: &mut ModelMeta, name: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    match name {
        "Application" => meta.application = Some(value.to_string()),
        n if n.eq_ignore_ascii_case("printer") || n.eq_ignore_ascii_case("printer_name") => {
            meta.printer = Some(value.to_string());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_application_before_resources() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Title">Vase</metadata>
  <metadata name="Application">BambuStudio 1.9.4</metadata>
  <metadata name="Printer">Bambu Lab X1C</metadata>
  <resources>
    <object id="1" type="model">
      <mesh><vertices><vertex x="0" y="0" z="0"/></vertices></mesh>
    </object>
  </resources>
</model>"#;
        let meta = parse(Cursor::new(xml.as_bytes()));
        assert_eq!(meta.application.as_deref(), Some("BambuStudio 1.9.4"));
        assert_eq!(meta.printer.as_deref(), Some("Bambu Lab X1C"));
    }

    #[test]
    fn stops_at_resources_and_tolerates_missing_metadata() {
        let xml = r#"<?xml version="1.0"?>
<model unit="millimeter">
  <resources>
    <object id="1"><mesh><vertices><vertex x="0"/></vertices></mesh></object>
  </resources>
</model>"#;
        let meta = parse(Cursor::new(xml.as_bytes()));
        assert!(meta.application.is_none());
        assert!(meta.printer.is_none());
    }

    #[test]
    fn empty_metadata_is_ignored() {
        let xml = r#"<model><metadata name="Application">  </metadata><resources/></model>"#;
        let meta = parse(Cursor::new(xml.as_bytes()));
        assert!(meta.application.is_none());
    }
}
