use std::fmt;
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Route {
    Network(SocketAddr),
    Cable,
}

impl Route {
    pub(crate) fn via(self) -> Via {
        match self {
            Self::Network(_) => Via::Network,
            Self::Cable => Via::Cable,
        }
    }
}

impl fmt::Display for Route {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(address) => write!(formatter, "{address}"),
            Self::Cable => formatter.write_str("the cable"),
        }
    }
}
