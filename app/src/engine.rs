//! Shared model loader and streaming recognizer for all three desktop platforms.
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
pub static RIZEH: &[u8] = include_bytes!("../../models/shenava-rizeh-v1.6.tzf");
pub static SILERO_VAD: &[u8] = include_bytes!("../../models/silero_vad.onnx");
use tinyasr::{Files, Models};

const MAX_BYTES: u64 = 256 * 1024 * 1024;
pub struct Model {
    pub engine: Models,
    pub path: Option<PathBuf>,
    pub fa: bool,
    pub en: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Read,
    Format,
    Language,
    Save,
}
// Limit the decompressed size independently of the gzip header.
fn read_model(reader: impl Read) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    reader
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|_| Error::Format)?;
    if data.len() as u64 > MAX_BYTES || !data.starts_with(b"TZF") {
        return Err(Error::Format);
    }
    Ok(data)
}

impl Model {
    pub fn load(path: Option<PathBuf>, threads: usize) -> Result<Self, Error> {
        let bytes;
        let asr = if let Some(file) = path.as_ref() {
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or(Error::Read)?
                .to_ascii_lowercase();
            let gzip = name.ends_with(".tzf.gz");
            if !gzip && !name.ends_with(".tzf") {
                return Err(Error::Format);
            }
            let f = fs::File::open(file).map_err(|_| Error::Read)?;
            let meta = f.metadata().map_err(|_| Error::Read)?;
            if !meta.is_file() || meta.len() > MAX_BYTES {
                return Err(Error::Format);
            }
            bytes = if gzip {
                read_model(flate2::read::GzDecoder::new(f))?
            } else {
                read_model(f)?
            };
            bytes.as_slice()
        } else {
            RIZEH
        };
        let mut engine = Models::load(Files {
            asr,
            vad: SILERO_VAD,
        })
        .map_err(|_| Error::Format)?;
        let fa = tinyasr::Session::new(&engine, "fa", Default::default()).is_ok();
        let en = tinyasr::Session::new(&engine, "en", Default::default()).is_ok();
        if !fa && !en {
            return Err(Error::Language);
        }
        engine.set_threads(threads);
        Ok(Model {
            engine,
            path,
            fa,
            en,
        })
    }
    pub fn name(&self) -> &str {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .unwrap_or("Shenava Rizeh v1.6  ·  Reza2kn")
    }
}

/// One hold of the hotkey: the live recognizer, and what it has said so far.
pub struct Run<'m> {
    session: tinyasr::Session<'m>,
    /// Only words committed by the recognizer, never the provisional preview.
    final_text: String,
    /// What the live text window shows.
    pub shown: String,
}

impl<'m> Run<'m> {
    pub fn create(
        models: &'m tinyasr::Models,
        beam: usize,
        low_cpu: bool,
        context: Option<&str>,
        lang: &str,
    ) -> Result<Run<'m>, String> {
        // on a small machine the live recognizer takes it easier (the words come a little later)
        let session = tinyasr::Session::new(
            models,
            lang,
            tinyasr::Options {
                beam,
                low_cpu,
                ..Default::default()
            },
        )?;
        let mut run = Run {
            session,
            final_text: String::new(),
            shown: String::new(),
        };
        if let Some(context) = context {
            run.session
                .set_context(&[(context, 1.0)], tinyasr::DEFAULT_CONTEXT_SCORE);
        }
        Ok(run)
    }

    /// Returns whether the live preview changed.
    pub fn hear(&mut self, piece: &[f32]) -> bool {
        let events = self.session.push(piece);
        self.take(events)
    }

    /// A commit can arrive well into the next sentence. Only the session knows
    /// which audio is still open, including any buffered partial frame.
    pub fn finish(mut self) -> String {
        let events = self.session.finish();
        self.take(events);
        one_spacing(&self.final_text)
    }

    /// Takes what the events say into the text shown; whether that text changed.
    fn take(&mut self, events: Vec<tinyasr::Event>) -> bool {
        let mut shown: Option<String> = None;
        for event in events {
            match event {
                tinyasr::Event::Commit(words) => {
                    add_words(&mut self.final_text, &words);
                    shown = Some(self.final_text.clone());
                }
                tinyasr::Event::Replace(words) => {
                    self.final_text.clear();
                    add_words(&mut self.final_text, &words);
                    shown = Some(self.final_text.clone());
                }
                tinyasr::Event::Partial { open, tail } => {
                    // the open sentence is decoded again with all the context so far, and the stream adds its newest words
                    let mut text = self.final_text.clone();
                    add_words(&mut text, &open);
                    add_words(&mut text, &tail);
                    shown = Some(text);
                }
                tinyasr::Event::Eou { .. } => {}
            }
        }
        match shown {
            Some(text) if text != self.shown => {
                self.shown = text;
                true
            }
            _ => false,
        }
    }
}

/// Puts words after a text, a space between words.
fn add_words(text: &mut String, words: &[tinyasr::Word]) {
    for (index, word) in words.iter().enumerate() {
        if (index > 0 || !text.is_empty()) && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

/// One space between words, none at the ends.
fn one_spacing(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_broken_models() {
        let file =
            std::env::temp_dir().join(format!("rustgofteh-broken-{}.tzf", std::process::id()));
        fs::write(&file, b"TZF3").unwrap();
        assert!(matches!(
            Model::load(Some(file.clone()), 1),
            Err(Error::Format)
        ));
        fs::remove_file(&file).unwrap();
        assert!(matches!(Model::load(Some(file), 1), Err(Error::Read)));
    }
    #[test]
    fn gzip_round_trip_and_corrupt_archive() {
        use std::io::Write;
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        zip.write_all(b"TZF7test").unwrap();
        let data = zip.finish().unwrap();
        assert_eq!(
            read_model(flate2::read::GzDecoder::new(data.as_slice())).unwrap(),
            b"TZF7test"
        );
        assert_eq!(
            read_model(flate2::read::GzDecoder::new(&data[..data.len() - 1])),
            Err(Error::Format)
        );
    }
    #[test]
    fn external_model_uses_same_loader_as_bundled() {
        let m = Model::load(Some("../models/shenava-rizeh-v1.6.tzf".into()), 1).unwrap();
        assert!(m.fa && m.en);
        assert_eq!(m.name(), "shenava-rizeh-v1.6.tzf");
    }
}
