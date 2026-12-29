//! Socket addresses, and looking them up.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

use sealed::Lookup;

use crate::backend::HandleImpl;

/// What can be turned into socket addresses.
pub trait ToSocketAddrs: sealed::Sealed {}

impl<T: sealed::Sealed + ?Sized> ToSocketAddrs for T {}

mod sealed {
    use std::net::SocketAddr;

    pub trait Sealed {
        fn lookup(&self) -> Lookup;
    }

    #[derive(Debug)]
    pub enum Lookup {
        Known(Vec<SocketAddr>),
        /// A name and a port.
        Name(String, u16),
        /// `name:port`.
        Text(String),
    }
}
use sealed::Sealed;

macro_rules! known {
    ($($addr:ty),*) => {$(
        impl Sealed for $addr {
            fn lookup(&self) -> Lookup {
                Lookup::Known(vec![SocketAddr::from(*self)])
            }
        }
    )*};
}
known!(SocketAddr, SocketAddrV4, SocketAddrV6, (IpAddr, u16), (Ipv4Addr, u16), (Ipv6Addr, u16));

impl Sealed for [SocketAddr] {
    fn lookup(&self) -> Lookup {
        Lookup::Known(self.to_vec())
    }
}

impl Sealed for str {
    fn lookup(&self) -> Lookup {
        self.parse().map_or_else(|_| Lookup::Text(self.to_owned()), |addr| Lookup::Known(vec![addr]))
    }
}

impl Sealed for String {
    fn lookup(&self) -> Lookup {
        self.as_str().lookup()
    }
}

impl Sealed for (&str, u16) {
    fn lookup(&self) -> Lookup {
        let (name, port) = *self;
        name.parse().map_or_else(|_| Lookup::Name(name.to_owned(), port), |ip| Lookup::Known(vec![SocketAddr::new(ip, port)]))
    }
}

impl Sealed for (String, u16) {
    fn lookup(&self) -> Lookup {
        (self.0.as_str(), self.1).lookup()
    }
}

impl<T: Sealed + ?Sized> Sealed for &T {
    fn lookup(&self) -> Lookup {
        (**self).lookup()
    }
}

/// The addresses of `host`. A name is looked up on the blocking pool.
///
/// # Errors
///
/// The error of the lookup.
pub async fn lookup_host<B: HandleImpl, T: ToSocketAddrs>(host: T) -> io::Result<impl Iterator<Item = SocketAddr>> {
    resolve::<B, _>(&host).await.map(Vec::into_iter)
}

/// The future does not borrow `host`, which may not be `Sync`.
pub(super) fn resolve<B: HandleImpl, T: ToSocketAddrs + ?Sized>(host: &T) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + use<B, T> {
    looked_up::<B>(host.lookup())
}

async fn looked_up<B: HandleImpl>(lookup: Lookup) -> io::Result<Vec<SocketAddr>> {
    use std::net::ToSocketAddrs;

    if let Lookup::Known(addrs) = lookup {
        return Ok(addrs);
    }
    let work = move || match lookup {
        Lookup::Known(addrs) => Ok(addrs),
        Lookup::Name(name, port) => Ok((name.as_str(), port).to_socket_addrs()?.collect()),
        Lookup::Text(text) => Ok(text.to_socket_addrs()?.collect()),
    };
    crate::task::output_of(crate::current::<B>().spawn_blocking(work).await)
}
