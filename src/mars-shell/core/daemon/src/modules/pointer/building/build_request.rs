use std::path::PathBuf;

use super::ready_made::ReadyMade;
use super::recolour::Recolour;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::modules::pointer) struct BuildRequest {
    pub name: String,
    pub drawings: Option<PathBuf>,
    pub ready: ReadyMade,
    pub recolour: Option<Recolour>,
    pub size: u32,
}
