mod info;
mod items;
pub(super) mod lookup;
mod mount_notice;
mod order;
mod roots;
mod serving;

use mars_core_proto::Kind;

use crate::module::{BoxFuture, Ctx, Module};
use serving::Serving;

pub(super) struct Trash;

const FAMILIES: &[(&str, Kind)] = &[
    ("trash.items/*", Kind::List),
    ("trash.summary/*", Kind::State),
];

impl Module for Trash {
    fn id(&self) -> &'static str {
        "trash"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        FAMILIES
            .iter()
            .map(|(name, kind)| ((*name).to_string(), *kind))
            .collect()
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Serving::new(ctx).run().await })
    }
}
