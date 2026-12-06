use std::iter;

use super::installed::Installed;
use super::machine::Kernel;

const HEADERS_SUFFIX: &str = "-headers";

pub(super) struct KernelPackages {
    pub(super) prebuilt: fn(&str) -> Option<&'static str>,
    pub(super) dkms: &'static str,
    pub(super) carrying_the_module: &'static [&'static str],
}

impl KernelPackages {
    #[must_use]
    pub(super) fn for_kernels(&self, kernels: &[Kernel]) -> Vec<String> {
        let prebuilt: Option<Vec<&str>> = kernels
            .iter()
            .map(|kernel| (self.prebuilt)(&kernel.package))
            .collect();
        match prebuilt {
            Some(prebuilt) if !prebuilt.is_empty() => {
                prebuilt.into_iter().map(String::from).collect()
            }
            _ => iter::once(self.dkms.to_string())
                .chain(
                    kernels
                        .iter()
                        .map(|kernel| format!("{}{HEADERS_SUFFIX}", kernel.package)),
                )
                .collect(),
        }
    }

    #[must_use]
    pub(super) fn installed_module_packages(&self, installed: &Installed) -> Vec<&'static str> {
        self.carrying_the_module
            .iter()
            .copied()
            .filter(|name| installed.has(name))
            .collect()
    }
}
