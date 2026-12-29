//! A TLS library that is not rustls beneath the streams: a toy, which greets, scrambles and says goodbye.

use std::io::{self, IoSlice, Read, Write};
use std::sync::Arc;

use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio_rustls::source::{ClientSource, ServerSource, Session};
use tokio_rustls::{client, server, TlsAcceptor, TlsConnector};

/// How much it encrypts before it has to write.
const ROOM: usize = 1000;

struct Toy {
    key: u8,
    /// From the wire, and not looked at.
    raw: Vec<u8>,
    plaintext: Vec<u8>,
    /// For the wire.
    out: Vec<u8>,
    greeted: bool,
    /// The peer said goodbye.
    closed: bool,
    /// The wire has ended.
    over: bool,
    alpn: Option<Vec<Vec<u8>>>,
    peer: String,
}

impl Toy {
    fn new(key: u8, peer: &str, alpn: Option<Vec<Vec<u8>>>) -> Self {
        let (raw, plaintext, out) = (Vec::new(), Vec::new(), vec![b'H', key]);
        Self { key, raw, plaintext, out, greeted: false, closed: false, over: false, alpn, peer: peer.to_owned() }
    }
}

impl Session for Toy {
    fn read_tls(&mut self, wire: &mut dyn Read) -> io::Result<usize> {
        let mut part = [0; 100];
        let count = wire.read(&mut part)?;
        self.raw.extend_from_slice(&part[..count]);
        self.over |= count == 0;
        Ok(count)
    }

    fn process_new_packets(&mut self) -> io::Result<()> {
        loop {
            match *self.raw.as_slice() {
                [b'H', key, ..] if !self.greeted && key == self.key => {
                    self.greeted = true;
                    self.raw.drain(..2);
                }
                [b'D', len, ..] if self.greeted && self.raw.len() >= 2 + usize::from(len) => {
                    self.plaintext.extend(self.raw.drain(..2 + usize::from(len)).skip(2).map(|byte| byte ^ self.key));
                }
                [b'C', ..] if self.greeted => {
                    self.closed = true;
                    self.raw.clear();
                }
                [] | [b'H'] | [b'D', ..] => return Ok(()),
                _ => {
                    self.out.push(b'!');
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "not a friend"));
                }
            }
        }
    }

    fn write_tls(&mut self, wire: &mut dyn Write) -> io::Result<usize> {
        let count = wire.write(&self.out)?;
        self.out.drain(..count);
        Ok(count)
    }

    fn wants_read(&self) -> bool {
        self.plaintext.is_empty() && !self.closed && !self.over
    }

    fn wants_write(&self) -> bool {
        !self.out.is_empty()
    }

    fn is_handshaking(&self) -> bool {
        !self.greeted
    }

    fn plaintext(&mut self) -> io::Result<&[u8]> {
        match (self.plaintext.is_empty(), self.closed, self.over) {
            (true, false, true) => Err(io::ErrorKind::UnexpectedEof.into()),
            (true, false, false) => Err(io::ErrorKind::WouldBlock.into()),
            _ => Ok(&self.plaintext),
        }
    }

    fn consume(&mut self, amount: usize) {
        self.plaintext.drain(..amount);
    }

    fn write(&mut self, plaintext: &[u8]) -> io::Result<usize> {
        let count = plaintext.len().min(255).min(ROOM.saturating_sub(self.out.len()));
        if count > 0 {
            self.out.extend([b'D', count as u8]);
            self.out.extend(plaintext[..count].iter().map(|byte| byte ^ self.key));
        }
        Ok(count)
    }

    fn send_close_notify(&mut self) {
        self.out.push(b'C');
    }
}

enum ToyTls {}

struct Config {
    key: u8,
}

impl ClientSource for ToyTls {
    type Config = Config;
    type ServerName = &'static str;
    type Session = Toy;

    fn connect(config: &Arc<Config>, name: &'static str, alpn: Option<Vec<Vec<u8>>>) -> io::Result<Toy> {
        if name.is_empty() {
            Err(io::ErrorKind::InvalidInput.into())
        } else {
            Ok(Toy::new(config.key, name, alpn))
        }
    }
}

impl ServerSource for ToyTls {
    type Config = Config;
    type Session = Toy;

    fn accept(config: &Arc<Config>) -> io::Result<Toy> {
        Ok(Toy::new(config.key, "", None))
    }
}

async fn connected(room: usize) -> (client::TlsStream<DuplexStream, Toy>, server::TlsStream<DuplexStream, Toy>) {
    let (near, far) = duplex(room);
    let connector = TlsConnector::<ToyTls>::with_config(Arc::new(Config { key: 0x5a }));
    let acceptor = TlsAcceptor::<ToyTls>::with_config(Arc::new(Config { key: 0x5a }));
    let (client, server) = tokio::join!(connector.connect("peer", near), acceptor.clone().accept(far));
    (client.unwrap(), server.unwrap())
}

#[tokio::test]
async fn bytes_go_both_ways_and_the_end_is_told() {
    let (mut client, mut server) = connected(64).await;
    let text: Vec<u8> = (0..20_000_u32).map(|number| (number % 251) as u8).collect();
    let echo = async {
        let mut heard = Vec::new();
        server.read_to_end(&mut heard).await.unwrap();
        server.write_all(&heard).await.unwrap();
        server.shutdown().await.unwrap();
    };
    let ask = async {
        client.write_all(&text).await.unwrap();
        client.shutdown().await.unwrap();
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).await.unwrap();
        answer
    };
    let ((), answer) = tokio::join!(echo, ask);
    assert!(answer == text);
}

#[tokio::test]
async fn it_is_scrambled_on_the_wire() {
    let (near, mut wire) = duplex(1000);
    let connector = TlsConnector::<ToyTls>::with_config(Arc::new(Config { key: 1 }));
    wire.write_all(&[b'H', 1]).await.unwrap();
    let mut client = connector.connect("peer", near).await.unwrap();
    // Without a method of its own for it, the library gets one of the buffers.
    assert_eq!(client.write_vectored(&[IoSlice::new(b""), IoSlice::new(b"abc"), IoSlice::new(b"d")]).await.unwrap(), 3);
    client.flush().await.unwrap();
    let mut seen = [0; 7];
    wire.read_exact(&mut seen).await.unwrap();
    assert_eq!(&seen, &[b'H', 1, b'D', 3, b'a' ^ 1, b'b' ^ 1, b'c' ^ 1]);
}

#[tokio::test]
async fn a_peer_that_goes_without_goodbye_is_an_error() {
    let (mut client, server) = connected(64).await;
    drop(server);
    assert_eq!(client.read_u8().await.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
}

#[tokio::test]
async fn a_refused_handshake_gives_the_error_the_transport_and_an_alert() {
    let (near, mut wire) = duplex(1000);
    let acceptor = TlsAcceptor::<ToyTls>::with_config(Arc::new(Config { key: 1 }));
    wire.write_all(&[b'H', 2]).await.unwrap();
    let Err((error, transport)) = acceptor.accept(near).into_fallible().await else { panic!("accepted") };
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    drop(transport);
    let mut seen = Vec::new();
    wire.read_to_end(&mut seen).await.unwrap();
    assert_eq!(seen, [b'H', 1, b'!']);
}

#[tokio::test]
async fn the_source_hears_of_name_and_protocols_and_may_refuse() {
    let connector = TlsConnector::<ToyTls>::with_config(Arc::new(Config { key: 1 }));
    let (near, mut wire) = duplex(1000);
    wire.write_all(&[b'H', 1]).await.unwrap();
    let client = connector.with_alpn(vec![b"h2".to_vec()]).connect_with("peer", near, |toy| assert!(!toy.greeted)).await.unwrap();
    let (_, toy) = client.get_ref();
    assert_eq!((toy.peer.as_str(), toy.alpn.as_deref()), ("peer", Some(&[b"h2".to_vec()][..])));
    let Err(error) = connector.connect("", duplex(1).0).await else { panic!("connected") };
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

/// rustls without a provider of its own features takes the one in the config. (`ring`'s stands for the application's here.)
#[cfg(feature = "ring")]
#[tokio::test]
async fn rustls_takes_the_provider_of_the_config() {
    use rustls::crypto::{ring, CryptoProvider};
    use rustls::pki_types::{PrivateKeyDer, ServerName};
    use rustls::{CipherSuite, ClientConfig, RootCertStore, ServerConfig};

    let suite = CipherSuite::TLS13_CHACHA20_POLY1305_SHA256;
    let mut provider: CryptoProvider = ring::default_provider();
    provider.cipher_suites.retain(|known| known.suite() == suite);
    let provider = Arc::new(provider);
    let certified = rcgen::generate_simple_self_signed(vec!["foobar.com".to_owned()]).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(certified.cert.der().clone()).unwrap();
    let key = PrivateKeyDer::try_from(certified.signing_key.serialize_der()).unwrap();
    let server = ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key)
        .unwrap();
    let client = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let (near, far) = duplex(4096);
    let (connector, acceptor) = (TlsConnector::from(Arc::new(client)), TlsAcceptor::from(Arc::new(server)));
    let (client, server) = tokio::join!(connector.connect(ServerName::try_from("foobar.com").unwrap(), near), acceptor.accept(far));
    assert_eq!(client.unwrap().get_ref().1.negotiated_cipher_suite().unwrap().suite(), suite);
    drop(server.unwrap());
}
