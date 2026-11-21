use std::io;
use std::net::Ipv4Addr;
use std::net::SocketAddr;

use mars_link_proto::LINK_PORTS;
use tokio::net::TcpListener;

pub(crate) fn bind_in_link_ports() -> io::Result<TcpListener> {
    let count = LINK_PORTS.end() - LINK_PORTS.start() + 1;
    let mut offset = [0; 2];
    getrandom::fill(&mut offset).expect("the operating system's random source is available");
    let start = u16::from_be_bytes(offset) % count;
    let mut last_error = io::Error::from(io::ErrorKind::AddrInUse);
    for step in 0..count {
        let port = LINK_PORTS.start() + (start + step) % count;
        match std::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))) {
            Ok(listener) => {
                listener.set_nonblocking(true)?;
                return TcpListener::from_std(listener);
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
