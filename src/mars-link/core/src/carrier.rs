use std::fmt;
use std::net::IpAddr;
use std::net::SocketAddr;

use serde::Serialize;
use tokio::io::AsyncRead;
use tokio::io::AsyncWrite;

pub trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}

pub type Carrier = Box<dyn Duplex>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Network,
    Cable,
}

impl Via {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Cable => "cable",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Cable,
    Wifi,
    WifiDirect,
}

impl LinkKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cable => "cable",
            Self::Wifi => "wifi",
            Self::WifiDirect => "wifi_direct",
        }
    }

    #[must_use]
    pub fn via(self) -> Via {
        match self {
            Self::Cable => Via::Cable,
            Self::Wifi | Self::WifiDirect => Via::Network,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Route {
    Network { peer: SocketAddr, local: IpAddr },
    Cable,
}

impl Route {
    pub(crate) fn via(self) -> Via {
        match self {
            Self::Network { .. } => Via::Network,
            Self::Cable => Via::Cable,
        }
    }

    pub(crate) fn interface(self) -> Option<String> {
        match self {
            Self::Network { local, .. } => crate::networks::interface_of(local),
            Self::Cable => None,
        }
    }
}

impl fmt::Display for Route {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network { peer, .. } => write!(formatter, "{peer}"),
            Self::Cable => formatter.write_str("the cable"),
        }
    }
}
