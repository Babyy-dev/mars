use std::env;
use std::path::PathBuf;

use thiserror::Error;

pub(crate) const USAGE: &str = "usage: mars-depth IN MAP.png FACTS.json --model MODEL.onnx";

#[derive(Debug, Error)]
pub(crate) enum ArgumentError {
    #[error("{0} needs a value")]
    MissingValue(String),
    #[error("unknown argument {0:?}")]
    Unknown(String),
    #[error("IN, MAP and FACTS are all needed")]
    MissingPaths,
    #[error("--model is needed")]
    MissingModel,
    #[error("--model needs a file name")]
    UnnamedModel,
}

pub(crate) struct Arguments {
    pub input: PathBuf,
    pub map: PathBuf,
    pub facts: PathBuf,
    pub model: PathBuf,
    pub model_name: String,
}

impl Arguments {
    pub(crate) fn from_args() -> Result<Arguments, ArgumentError> {
        let mut paths = Vec::new();
        let mut model = None;
        let mut args = env::args_os().skip(1);
        while let Some(arg) = args.next() {
            let text = arg.to_string_lossy().into_owned();
            match text.as_str() {
                "--model" => {
                    let value = args.next().ok_or(ArgumentError::MissingValue(text))?;
                    model = Some(PathBuf::from(value));
                }
                flag if flag.starts_with("--") => return Err(ArgumentError::Unknown(text)),
                _ => paths.push(PathBuf::from(arg)),
            }
        }
        let [input, map, facts] =
            <[PathBuf; 3]>::try_from(paths).map_err(|_| ArgumentError::MissingPaths)?;
        let model = model.ok_or(ArgumentError::MissingModel)?;
        let model_name = model
            .file_stem()
            .ok_or(ArgumentError::UnnamedModel)?
            .to_string_lossy()
            .into_owned();
        Ok(Arguments {
            input,
            map,
            facts,
            model,
            model_name,
        })
    }
}
