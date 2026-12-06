use super::machine::CpuMaker;

const INTEL: &str = "intel-ucode";
const AMD: &str = "amd-ucode";

#[must_use]
pub(super) fn package_for(maker: CpuMaker) -> Option<&'static str> {
    match maker {
        CpuMaker::Intel => Some(INTEL),
        CpuMaker::Amd => Some(AMD),
        CpuMaker::Other => None,
    }
}

#[must_use]
pub(super) fn wanted(name: &str) -> bool {
    name == INTEL || name == AMD
}
