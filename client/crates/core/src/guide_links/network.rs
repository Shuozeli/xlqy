//! Whether the website can be reached at all. The desktop system and Android
//! open an address without saying that there is no network.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};

const HOST: (&str, u16) = ("xlqy.koevol.com", 443);

/// The name is found and there is a way to it. May take seconds, so not on the
/// thread that draws. Nothing is sent to the website.
pub fn website_in_reach() -> bool {
    // A name from the system's cache is found in airplane mode too.
    HOST.to_socket_addrs().is_ok_and(|mut addresses| addresses.any(has_route))
}

/// Connecting a UDP socket sends nothing: the system only looks for a route.
fn has_route(address: SocketAddr) -> bool {
    let any = match address {
        SocketAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        SocketAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
    };
    UdpSocket::bind(any).and_then(|socket| socket.connect(address)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_this_computer_has_a_route() {
        // Arrange
        let own = SocketAddr::from((Ipv4Addr::LOCALHOST, 443));

        // Act
        let route = has_route(own);

        // Assert
        assert!(route);
    }
}
