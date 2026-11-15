mod acts;
mod base64;
mod codes;
mod commands;
mod ocr;
mod paragraphs;
mod picture;
mod resample;
mod screen_translation;
mod sections;
mod selection;
mod session;
mod shot;
mod translate;
mod word_moves;

use mars_core_proto::Kind;
use serde_json::Value;

use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use session::Lens as Session;

pub(super) struct Lens;

impl Module for Lens {
    fn id(&self) -> &'static str {
        "lens"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(session::TOPIC.into(), Kind::State)]
    }

    fn latest_key(&self, _verb: &str, _args: &Value) -> Option<String> {
        None
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(Session::run(ctx))
    }
}
