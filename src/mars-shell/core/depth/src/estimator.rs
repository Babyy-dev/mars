use std::num::NonZeroUsize;
use std::path::Path;
use std::thread;

use mars_picture::Size;
use ort::session::Session;
use ort::value::Tensor;
use thiserror::Error;

use crate::depth_map::DepthMap;
use crate::model_input::ModelInput;

const RUNTIME_LIBRARY: &str = "libonnxruntime.so";
const INPUT_NAME: &str = "pixel_values";
const OUTPUT_NAME: &str = "predicted_depth";
const MOST_THREADS: usize = 4;

#[derive(Debug, Error)]
pub(crate) enum EstimateError {
    #[error("loading {RUNTIME_LIBRARY}: {0}")]
    Runtime(#[from] ort::LoadDynamicError),
    #[error("{0}")]
    Model(#[from] ort::Error),
    #[error("the model gave {got} values for a {width}x{height} map")]
    Shape {
        got: usize,
        width: usize,
        height: usize,
    },
    #[error("the model gave a value that isn't a number")]
    NotFinite,
}

fn threads() -> usize {
    thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(MOST_THREADS)
}

pub(crate) fn estimated_depth(model: &Path, input: ModelInput) -> Result<DepthMap, EstimateError> {
    let environment = ort::init_from(RUNTIME_LIBRARY)?.build()?;
    let mut session = Session::builder(&environment)?
        .with_intra_threads(threads())
        .map_err(ort::Error::from)?
        .commit_from_file(model)?;
    let Size { width, height } = input.size;
    let tensor = Tensor::from_array(([1, 3, height, width], input.planes))?;
    let outputs = session.run(ort::inputs![INPUT_NAME => tensor])?;
    let (_, values) = outputs[OUTPUT_NAME].try_extract_tensor::<f32>()?;
    if values.len() != width * height {
        return Err(EstimateError::Shape {
            got: values.len(),
            width,
            height,
        });
    }
    if !values.iter().all(|value| value.is_finite()) {
        return Err(EstimateError::NotFinite);
    }
    Ok(DepthMap {
        width,
        height,
        values: values.to_vec(),
    })
}
