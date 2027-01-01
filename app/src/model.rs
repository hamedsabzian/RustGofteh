//! A session holds its own Arc so a model change never cuts off a dictation.
use crate::{settings, tr, win, RIZEH, SILERO_VAD};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, Arc, RwLock},
};
use tinyasr::{Files, Models};

const PATH_FILE: &str = "model.path";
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
impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::Read => tr(
                "فایل مدل خوانده نشد. مسیر و دسترسی به فایل را بررسی کنید.",
                "Cannot read this model. Check the file and its location.",
            ),
            Self::Format => tr(
                "فایل سازگار نیست. مدل معتبر tinyasr با حجم بازشدهٔ حداکثر ۲۵۶ مگابایت انتخاب کنید.",
                "Choose a valid .tzf or .tzf.gz model up to 256 MiB uncompressed.",
            ),
            Self::Language => tr(
                "این مدل از فارسی یا انگلیسی پشتیبانی نمی‌کند.",
                "This model supports neither Persian nor English.",
            ),
            Self::Save => tr(
                "ذخیرهٔ انتخاب مدل ممکن نشد.",
                "Could not save the model selection.",
            ),
        }
    }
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
    pub fn language(&self) -> &'static str {
        if self.en && (!self.fa || settings::SPEECH_EN.load(Relaxed)) {
            "en"
        } else {
            "fa"
        }
    }
}

pub struct Store {
    current: RwLock<Arc<Model>>,
    pub threads: usize,
}
impl Store {
    pub fn startup(threads: usize) -> Result<Self, Error> {
        let saved = win::data_dir().map(|root| root.join(PATH_FILE));
        let selected = match saved.as_ref().map(fs::read_to_string) {
            Some(Ok(path)) if !path.is_empty() => Some(PathBuf::from(path)),
            _ => None,
        };
        let model = if let Some(path) = selected {
            match Model::load(Some(path), threads) {
                Ok(model) => model,
                Err(err) => {
                    let fallback = Model::load(None, threads)?;
                    let _ = settings::write(PATH_FILE, b"");
                    win::message(
                        &format!(
                            "{}\n\n{}",
                            err.message(),
                            tr(
                                "مدل داخلی شنوا ریزه فعال شد.",
                                "Using the bundled Shenava Rizeh model."
                            )
                        ),
                        false,
                    );
                    fallback
                }
            }
        } else {
            Model::load(None, threads)?
        };
        Ok(Store {
            current: RwLock::new(Arc::new(model)),
            threads,
        })
    }
    pub fn current(&self) -> Arc<Model> {
        self.current.read().unwrap().clone()
    }
    pub fn activate(&self, model: Model) -> Result<(), Error> {
        let path = match &model.path {
            Some(p) => p.to_str().ok_or(Error::Read)?,
            None => "",
        };
        settings::write(PATH_FILE, path.as_bytes()).map_err(|_| Error::Save)?;
        *self.current.write().unwrap() = Arc::new(model);
        Ok(())
    }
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
