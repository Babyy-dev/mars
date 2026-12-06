mod auto;
mod cloudflare;
mod countries;
mod files;
mod glyphs;
mod locations;
mod profile;
mod status;
mod view;

pub(super) const NO_HELPER: &str = "mars-vpn isn't set up here yet: run setup.sh first.";

pub(in crate::modules::vpn) use auto::{LAST_USED, MOST_USED, auto_connect, trusted};
pub(in crate::modules::vpn) use cloudflare::{WARP_NAME, WARP_OFFER, warp, warp_profile};
pub(in crate::modules::vpn) use countries::{country_code, country_name, is_mullvad_name};
#[cfg(test)]
pub(in crate::modules::vpn) use files::Iface;
pub(in crate::modules::vpn) use files::{Files, Paths, read};
#[cfg(test)]
pub(in crate::modules::vpn) use locations::Group;
pub(in crate::modules::vpn) use locations::{locations, place_rows, server_rows};
pub(in crate::modules::vpn) use profile::{Profile, describe, key_title, resolve};
pub(in crate::modules::vpn) use status::{Status, StatusKind};
pub(in crate::modules::vpn) use view::{bar, cached_exit, cli, exit_is_fresh, panel};
