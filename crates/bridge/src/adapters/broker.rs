//! The broker the bridge publishes to, and how it logs in.

use std::fmt::{self, Debug, Display, Formatter};

/// The broker the bridge publishes to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Broker {
    pub host: BrokerHost,
    pub port: BrokerPort,
    pub credentials: Option<Credentials>,
    pub security: Security,
}

/// How the bridge protects its connection to the broker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Security {
    /// TLS, with a certificate the system trusts, made for the broker's host.
    VerifiedTls,
    /// TLS, with any certificate, even self-signed, expired or made for another host.
    UnverifiedTls,
    /// No TLS: the connection is not encrypted.
    PlainTcp,
}

impl Security {
    /// The port the broker listens on unless told otherwise.
    #[must_use]
    pub fn default_port(self) -> BrokerPort {
        match self {
            Self::VerifiedTls | Self::UnverifiedTls => BrokerPort::MQTT_OVER_TLS,
            Self::PlainTcp => BrokerPort::MQTT,
        }
    }
}

/// The name or IP address of the broker's host: not empty, without spaces, and with an IPv6 address in brackets, such as `[::1]`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrokerHost(String);

impl BrokerHost {
    #[must_use]
    pub fn new(host: String) -> Option<Self> {
        let bare_ipv6 = host.contains(':') && !host.starts_with('[');
        let valid = !host.is_empty() && !host.contains(char::is_whitespace) && !bare_ipv6;
        valid.then_some(Self(host))
    }

    /// The name or the IP address alone, with an IPv6 address out of its brackets, such as `::1`.
    pub(crate) fn unbracketed(&self) -> &str {
        self.0.strip_prefix('[').and_then(|host| host.strip_suffix(']')).unwrap_or(&self.0)
    }
}

impl Display for BrokerHost {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The TCP port the broker listens on, from 1 to 65535.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrokerPort(u16);

impl BrokerPort {
    /// The port of MQTT without TLS.
    pub const MQTT: Self = Self(1883);
    /// The port of MQTT over TLS.
    pub const MQTT_OVER_TLS: Self = Self(8883);

    #[must_use]
    pub fn parse(port: &str) -> Option<Self> {
        port.parse().ok().filter(|&port| port != 0).map(Self)
    }

    pub(crate) fn number(self) -> u16 {
        self.0
    }
}

/// The user name and the password the bridge logs in to the broker with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Credentials {
    username: Username,
    password: Password,
}

impl Credentials {
    #[must_use]
    pub fn new(username: Username, password: Password) -> Self {
        Self { username, password }
    }

    pub(crate) fn username(&self) -> &str {
        &self.username.0
    }

    pub(crate) fn password(&self) -> &str {
        &self.password.0
    }
}

/// MQTT gives the length of a user name or a password in two bytes.
const LONGEST_FIELD: usize = 65_535;

/// The user name the bridge logs in with: not empty, and fits in the 65,535 bytes MQTT allows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Username(String);

impl Username {
    #[must_use]
    pub fn new(username: String) -> Option<Self> {
        let valid = !username.is_empty() && username.len() <= LONGEST_FIELD;
        valid.then_some(Self(username))
    }
}

/// The password the bridge logs in with: not empty, and fits in the 65,535 bytes MQTT allows.
///
/// It is never shown, not even when debugging.
#[derive(Clone, Eq, PartialEq)]
pub struct Password(String);

impl Password {
    #[must_use]
    pub fn new(password: String) -> Option<Self> {
        let valid = !password.is_empty() && password.len() <= LONGEST_FIELD;
        valid.then_some(Self(password))
    }
}

impl Debug for Password {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password(hidden)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_host_name_or_an_address() {
        for host in ["broker.lan", "192.168.1.10", "[::1]"] {
            assert_eq!(BrokerHost::new(host.to_owned()).map(|host| host.to_string()).as_deref(), Some(host));
        }
    }

    #[test]
    fn takes_an_ipv6_address_out_of_its_brackets_and_leaves_a_name_or_an_ipv4_address_alone() {
        for (host, unbracketed) in [("broker.lan", "broker.lan"), ("192.168.1.10", "192.168.1.10"), ("[::1]", "::1"), ("[fe80::1]", "fe80::1")] {
            assert_eq!(BrokerHost::new(host.to_owned()).unwrap().unbracketed(), unbracketed);
        }
    }

    #[test]
    fn refuses_an_empty_host_one_with_spaces_or_a_bare_ipv6_address() {
        for host in ["", "broker lan", " broker", "::1", "fe80::1"] {
            assert_eq!(BrokerHost::new(host.to_owned()), None, "{host:?}");
        }
    }

    #[test]
    fn takes_a_port_from_1_to_65535() {
        assert_eq!(BrokerPort::parse("1").map(BrokerPort::number), Some(1));
        assert_eq!(BrokerPort::parse("65535").map(BrokerPort::number), Some(65_535));
    }

    #[test]
    fn refuses_a_port_out_of_range_or_not_a_number() {
        for port in ["0", "65536", "-1", "mqtt", "", " 1883"] {
            assert_eq!(BrokerPort::parse(port), None, "{port:?}");
        }
    }

    #[test]
    fn listens_on_8883_with_tls_and_1883_without() {
        assert_eq!(Security::VerifiedTls.default_port().number(), 8883);
        assert_eq!(Security::UnverifiedTls.default_port().number(), 8883);
        assert_eq!(Security::PlainTcp.default_port().number(), 1883);
    }

    #[test]
    fn refuses_an_empty_user_name_or_password_and_one_longer_than_mqtt_allows() {
        assert_eq!(Username::new(String::new()), None);
        assert_eq!(Password::new(String::new()), None);
        assert!(Username::new("a".repeat(LONGEST_FIELD)).is_some());
        assert_eq!(Username::new("a".repeat(LONGEST_FIELD + 1)), None);
        assert_eq!(Password::new("a".repeat(LONGEST_FIELD + 1)), None);
    }

    #[test]
    fn never_shows_the_password() {
        let credentials = Credentials::new(Username::new("gladys".to_owned()).unwrap(), Password::new("s3cret".to_owned()).unwrap());
        let shown = format!("{credentials:?}");
        assert!(shown.contains("gladys"), "{shown}");
        assert!(!shown.contains("s3cret"), "{shown}");
    }
}
