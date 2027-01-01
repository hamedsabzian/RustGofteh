//! A session holds its own Arc so a model change never cuts off a dictation.
pub use crate::engine::{Error, Model};
use crate::{settings, tr, win};
use std::{
    fs,
    path::PathBuf,
    sync::{atomic::Ordering::Relaxed, Arc, RwLock},
};
const PATH_FILE: &str = "model.path";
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

impl Model {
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
    #[cfg(test)]
    pub fn bundled_for_test() -> Self {
        Self {
            current: RwLock::new(Arc::new(Model::load(None, 1).unwrap())),
            threads: 1,
        }
    }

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
