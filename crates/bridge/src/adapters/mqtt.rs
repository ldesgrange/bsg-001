//! The MQTT adapter: one connection to the broker, kept open and reopened by itself, through which the bridge publishes.
//!
//! The connection runs in a task of its own, so a broker out of reach never holds up the device, and a device out of reach never touches the broker.
//! A message published while the broker is not connected is refused, and what still waited to be sent when the connection was lost is dropped: nothing is ever sent late, after reconnecting.

use std::future::{Future, ready};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bsg_001_application::{Attempts, PortError};
use bsg_001_domain::DeviceAddress;
use rumqttc::tokio_native_tls::native_tls::TlsConnector;
use rumqttc::{AsyncClient, Event, EventLoop, Incoming, MqttOptions, Outgoing, QoS, TlsConfiguration, Transport};
use tokio::task::JoinHandle;

use super::broker::{Broker, Security};
use crate::published::compact;
use crate::{Publisher, Retention, Topic};

/// How long the connection may stay silent before the client pings the broker, which takes the connection as lost after one and a half times as long.
const KEEP_ALIVE: Duration = Duration::from_secs(30);

/// How many messages may wait to be sent: more than the six of a minute.
const WAITING_MESSAGES: usize = 16;

/// How long disconnecting waits for the broker to be told.
const DISCONNECT_TIME_LIMIT: Duration = Duration::from_secs(2);

/// Publishes over one connection to the broker.
///
/// Messages are sent at most once, with quality of service 0: a message that does not arrive is replaced by the next minute's, and the broker never sends one again late.
pub struct MqttPublisher {
    client: AsyncClient,
    link: Arc<Link>,
    connection: JoinHandle<()>,
}

impl MqttPublisher {
    /// Connect to `broker`, in a task that keeps the connection open until [`MqttPublisher::disconnect`], reconnecting after each failure.
    ///
    /// It must be called within a Tokio runtime.
    #[must_use]
    pub fn connect(broker: &Broker, address: &DeviceAddress) -> Self {
        let (client, event_loop) = AsyncClient::new(options(broker, address), WAITING_MESSAGES);
        let link = Arc::new(Link::default());
        let connection = tokio::spawn(keep_connected(event_loop, Arc::clone(&link)));
        Self { client, link, connection }
    }

    /// Tell the broker the bridge disconnects, if it is connected, then close the connection.
    pub async fn disconnect(mut self) {
        if self.link.is_connected() && self.client.try_disconnect().is_ok() {
            let _ = tokio::time::timeout(DISCONNECT_TIME_LIMIT, &mut self.connection).await;
        }
        self.connection.abort();
    }
}

impl Publisher for MqttPublisher {
    fn publish(&self, topic: &Topic, payload: &str, retention: Retention) -> impl Future<Output = Result<(), PortError>> {
        ready(self.link.publish(&self.client, topic, payload, retention))
    }
}

/// How the client connects to `broker` for the device at `address`.
fn options(broker: &Broker, address: &DeviceAddress) -> MqttOptions {
    // The client checks the certificate against the host it is given, and OpenSSL takes `[::1]` for a name, so an IPv6 address goes without its brackets.
    // The client still finds it: it resolves `::1:8883` as the address before the last colon, and the port after it.
    let mut options = MqttOptions::new(format!("bsg001-{}", compact(address)), broker.host.unbracketed(), broker.port.number());
    // A clean session, so the broker keeps nothing for the bridge between connections.
    options.set_keep_alive(KEEP_ALIVE).set_clean_session(true).set_transport(transport(broker.security));
    if let Some(credentials) = &broker.credentials {
        options.set_credentials(credentials.username(), credentials.password());
    }
    options
}

/// How the client reaches the broker: the system's OpenSSL checks the certificate, unless it is to accept any.
fn transport(security: Security) -> Transport {
    match security {
        Security::VerifiedTls => Transport::tls_with_config(TlsConfiguration::Native),
        Security::UnverifiedTls => {
            let connector = TlsConnector::builder()
                .danger_accept_invalid_certs(true)
                .danger_accept_invalid_hostnames(true)
                .build()
                .expect("OpenSSL sets up a TLS connector");
            Transport::tls_with_config(TlsConfiguration::NativeConnector(connector))
        }
        Security::PlainTcp => Transport::Tcp,
    }
}

/// Keep the connection to the broker open, reconnecting after each failure, waiting longer each time, until the bridge disconnects.
async fn keep_connected(mut event_loop: EventLoop, link: Arc<Link>) {
    let mut attempts = Attempts::default();
    loop {
        match event_loop.poll().await {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                link.connected();
                attempts.succeeded();
            }
            Ok(Event::Outgoing(Outgoing::Disconnect)) => return,
            Ok(_) => {}
            Err(error) => {
                link.lost(&mut event_loop, error.to_string());
                tokio::time::sleep(attempts.failed(&error).wait).await;
            }
        }
    }
}

/// Whether the connection can take messages, shared by the publisher and the task that keeps the connection.
///
/// Its lock makes taking a message and losing the connection exclusive, so no message can slip in once the connection is taken as lost.
#[derive(Default)]
struct Link(Mutex<State>);

#[derive(Default)]
enum State {
    #[default]
    Connecting,
    Connected,
    /// Lost, for the reason the client gave.
    Lost(String),
}

impl Link {
    /// Hand a message to the connection, or refuse it when the broker is not connected or too many messages wait to be sent.
    fn publish(&self, client: &AsyncClient, topic: &Topic, payload: &str, retention: Retention) -> Result<(), PortError> {
        match &*self.state() {
            State::Connected => client
                .try_publish(topic.to_string(), QoS::AtMostOnce, retention == Retention::Retained, payload)
                .map_err(|_| "Too many messages wait to be sent to the broker.".into()),
            State::Connecting => Err("The bridge is not connected to the broker yet.".into()),
            State::Lost(reason) => Err(format!("The broker cannot be reached ({reason}).").into()),
        }
    }

    fn is_connected(&self) -> bool {
        matches!(*self.state(), State::Connected)
    }

    fn connected(&self) {
        *self.state() = State::Connected;
    }

    /// Refuse every message from now on, and drop those that still wait to be sent, so none is sent after reconnecting.
    fn lost(&self, event_loop: &mut EventLoop, reason: String) {
        let mut state = self.state();
        *state = State::Lost(reason);
        // `clean` moves the messages still waiting in the client's channel among those pending, which the next connection would send first.
        event_loop.clean();
        event_loop.pending.clear();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;
    use crate::adapters::broker::{BrokerHost, BrokerPort};

    fn topic() -> Topic {
        Topic::new("bsg-001/test").unwrap()
    }

    #[test]
    fn refuses_a_message_until_connected() {
        let (client, _event_loop) = AsyncClient::new(MqttOptions::new("test", "localhost", 1883), WAITING_MESSAGES);
        let error = Link::default().publish(&client, &topic(), "0.50", Retention::NotRetained).unwrap_err();
        assert_eq!(error.to_string(), "The bridge is not connected to the broker yet.");
    }

    #[test]
    fn drops_what_waits_to_be_sent_when_the_connection_is_lost_and_refuses_what_follows() {
        let (client, mut event_loop) = AsyncClient::new(MqttOptions::new("test", "localhost", 1883), WAITING_MESSAGES);
        let link = Link::default();
        link.connected();
        link.publish(&client, &topic(), "waiting", Retention::NotRetained).unwrap();
        link.lost(&mut event_loop, "I/O: Connection refused (os error 111)".to_owned());
        // What `clean` finds in the client's channel, the next connection would send first.
        event_loop.clean();
        assert!(event_loop.pending.is_empty());
        let error = link.publish(&client, &topic(), "late", Retention::NotRetained).unwrap_err();
        assert_eq!(error.to_string(), "The broker cannot be reached (I/O: Connection refused (os error 111)).");
    }

    #[test]
    fn checks_the_certificate_with_tls_unless_told_to_accept_any() {
        assert!(matches!(transport(Security::VerifiedTls), Transport::Tls(TlsConfiguration::Native)));
        assert!(matches!(transport(Security::UnverifiedTls), Transport::Tls(TlsConfiguration::NativeConnector(_))));
        assert!(matches!(transport(Security::PlainTcp), Transport::Tcp));
    }

    #[test]
    fn gives_the_client_an_ipv6_address_without_its_brackets() {
        for (host, given) in [("broker.lan", "broker.lan"), ("192.168.1.10", "192.168.1.10"), ("[::1]", "::1")] {
            let broker = Broker {
                host: BrokerHost::new(host.to_owned()).unwrap(),
                port: BrokerPort::MQTT_OVER_TLS,
                credentials: None,
                security: Security::VerifiedTls,
            };
            let options = options(&broker, &DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap());
            assert_eq!(options.broker_address(), (given.to_owned(), 8883));
        }
    }

    #[tokio::test]
    async fn reaches_a_broker_at_an_ipv6_address() {
        // A computer without IPv6 has no `::1` to listen on, and nothing to check.
        let Ok(listener) = TcpListener::bind("[::1]:0").await else { return };
        let port = listener.local_addr().unwrap().port().to_string();
        let broker = Broker {
            host: BrokerHost::new("[::1]".to_owned()).unwrap(),
            port: BrokerPort::parse(&port).unwrap(),
            credentials: None,
            security: Security::PlainTcp,
        };
        let publisher = MqttPublisher::connect(&broker, &DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap());
        let mut connection = accept(&listener).await;
        published_once_connected(&publisher, "0.50", Retention::NotRetained).await;
        assert_eq!(
            next_message(&mut connection).await,
            Some(("bsg-001/test".to_owned(), "0.50".to_owned(), Retention::NotRetained))
        );
        publisher.disconnect().await;
    }

    #[tokio::test]
    async fn gives_the_reason_tls_failed() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let broker = Broker {
            host: BrokerHost::new("127.0.0.1".to_owned()).unwrap(),
            port: BrokerPort::parse(&port).unwrap(),
            credentials: None,
            security: Security::VerifiedTls,
        };
        let publisher = MqttPublisher::connect(&broker, &DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap());
        // A server that answers the TLS handshake with what is not TLS.
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.expect("a connection").unwrap();
        stream.write_all(b"not TLS at all\r\n\r\n").await.unwrap();
        drop(stream);
        let refused = async {
            loop {
                match publisher.publish(&topic(), "0.50", Retention::NotRetained).await {
                    Err(error) if error.to_string() != "The bridge is not connected to the broker yet." => return error.to_string(),
                    _ => tokio::time::sleep(Duration::from_millis(10)).await,
                }
            }
        };
        let reason = tokio::time::timeout(Duration::from_secs(5), refused).await.expect("the connection fails");
        assert!(reason.starts_with("The broker cannot be reached (TLS: Native TLS error"), "{reason}");
        publisher.disconnect().await;
    }

    #[tokio::test]
    async fn never_sends_after_reconnecting_what_was_published_while_the_broker_was_out_of_reach() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let broker = Broker {
            host: BrokerHost::new("127.0.0.1".to_owned()).unwrap(),
            port: BrokerPort::parse(&port).unwrap(),
            credentials: None,
            security: Security::PlainTcp,
        };
        let publisher = MqttPublisher::connect(&broker, &DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap());

        let mut first = accept(&listener).await;
        published_once_connected(&publisher, "first", Retention::Retained).await;
        assert_eq!(next_message(&mut first).await, Some(("bsg-001/test".to_owned(), "first".to_owned(), Retention::Retained)));

        drop(first);
        refused_once_lost(&publisher, "stale").await;
        for _ in 0..3 {
            assert!(publisher.publish(&topic(), "stale", Retention::NotRetained).await.is_err());
        }

        let mut second = accept(&listener).await;
        published_once_connected(&publisher, "fresh", Retention::NotRetained).await;
        assert_eq!(
            next_message(&mut second).await,
            Some(("bsg-001/test".to_owned(), "fresh".to_owned(), Retention::NotRetained))
        );

        publisher.disconnect().await;
        assert_eq!(next_message(&mut second).await, None, "the bridge disconnects");
    }

    /// Publish `payload` until the connection takes it.
    async fn published_once_connected(publisher: &MqttPublisher, payload: &str, retention: Retention) {
        let publish = async {
            while publisher.publish(&topic(), payload, retention).await.is_err() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), publish).await.expect("the connection takes the message");
    }

    /// Publish `payload` until the publisher finds the connection lost and refuses it.
    async fn refused_once_lost(publisher: &MqttPublisher, payload: &str) {
        let publish = async {
            while publisher.publish(&topic(), payload, Retention::NotRetained).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), publish).await.expect("the publisher refuses the message");
    }

    /// Accept a connection that starts a clean session, and acknowledge it, as a broker does.
    async fn accept(listener: &TcpListener) -> TcpStream {
        // The publisher waits 5 seconds after losing a connection before it reconnects.
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept()).await.expect("a connection").unwrap();
        let (header, body) = read_packet(&mut stream).await.expect("CONNECT");
        assert_eq!(header >> 4, 1, "CONNECT");
        // The connect flags follow the protocol name, length first, and the protocol level.
        assert_eq!(body[7] & 0b10, 0b10, "a clean session");
        stream.write_all(&[0x20, 0x02, 0x00, 0x00]).await.unwrap();
        stream
    }

    /// The topic, the payload and the retention of the next message published, answering pings, or nothing once the bridge disconnects.
    async fn next_message(stream: &mut TcpStream) -> Option<(String, String, Retention)> {
        loop {
            let (header, body) = read_packet(stream).await?;
            match header >> 4 {
                3 => {
                    assert_eq!(header & 0b0110, 0, "QoS 0");
                    let length = usize::from(u16::from_be_bytes([body[0], body[1]]));
                    let topic = String::from_utf8(body[2..2 + length].to_vec()).unwrap();
                    let payload = String::from_utf8(body[2 + length..].to_vec()).unwrap();
                    let retention = if header & 1 == 1 { Retention::Retained } else { Retention::NotRetained };
                    return Some((topic, payload, retention));
                }
                12 => stream.write_all(&[0xD0, 0x00]).await.unwrap(),
                _ => return None,
            }
        }
    }

    /// The first byte and the body of the next packet, or nothing once the connection is closed.
    async fn read_packet(stream: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
        let header = stream.read_u8().await.ok()?;
        let (mut length, mut shift) = (0_usize, 0);
        loop {
            let byte = stream.read_u8().await.ok()?;
            length |= usize::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.ok()?;
        Some((header, body))
    }
}
