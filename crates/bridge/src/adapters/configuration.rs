//! The configuration of the bridge, read from environment variables and checked when it starts.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use bsg_001_domain::{DeviceAddress, DeviceValidationError};

use super::broker::{Broker, BrokerHost, BrokerPort, Credentials, Password, Security, Username};

pub const ADDRESS_VARIABLE: &str = "BSG_001_ADDRESS";
pub const HOST_VARIABLE: &str = "BSG_001_MQTT_HOST";
pub const PORT_VARIABLE: &str = "BSG_001_MQTT_PORT";
pub const USERNAME_VARIABLE: &str = "BSG_001_MQTT_USERNAME";
pub const PASSWORD_VARIABLE: &str = "BSG_001_MQTT_PASSWORD";
pub const ACCEPT_INVALID_CERTIFICATE_VARIABLE: &str = "BSG_001_MQTT_ACCEPT_INVALID_CERTIFICATE";
pub const WITHOUT_TLS_VARIABLE: &str = "BSG_001_MQTT_WITHOUT_TLS";

/// What the bridge needs to run: the device it reads, and the broker it publishes to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Configuration {
    pub address: DeviceAddress,
    pub broker: Broker,
}

impl Configuration {
    /// Read the configuration from the environment, where a variable set but empty counts as not set.
    pub fn from_environment(variable: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigurationError> {
        let variable = |name: &str| variable(name).filter(|value| !value.is_empty());
        let address = variable(ADDRESS_VARIABLE).ok_or(ConfigurationError::MissingAddress)?;
        let address = DeviceAddress::new(address).map_err(ConfigurationError::Address)?;
        let host = variable(HOST_VARIABLE).ok_or(ConfigurationError::MissingHost)?;
        let host = BrokerHost::new(host.clone()).ok_or(ConfigurationError::Host(host))?;
        let security = match (
            switch(variable(ACCEPT_INVALID_CERTIFICATE_VARIABLE), ACCEPT_INVALID_CERTIFICATE_VARIABLE)?,
            switch(variable(WITHOUT_TLS_VARIABLE), WITHOUT_TLS_VARIABLE)?,
        ) {
            (false, false) => Security::VerifiedTls,
            (true, false) => Security::UnverifiedTls,
            (false, true) => Security::PlainTcp,
            (true, true) => return Err(ConfigurationError::CertificateWithoutTls),
        };
        let port = match variable(PORT_VARIABLE) {
            None => security.default_port(),
            Some(port) => BrokerPort::parse(&port).ok_or(ConfigurationError::Port(port))?,
        };
        let credentials = match (variable(USERNAME_VARIABLE), variable(PASSWORD_VARIABLE)) {
            (None, None) => None,
            (Some(username), Some(password)) => Some(Credentials::new(
                Username::new(username).ok_or(ConfigurationError::TooLong(USERNAME_VARIABLE))?,
                Password::new(password).ok_or(ConfigurationError::TooLong(PASSWORD_VARIABLE))?,
            )),
            _ => return Err(ConfigurationError::HalfCredentials),
        };
        Ok(Self {
            address,
            broker: Broker {
                host,
                port,
                credentials,
                security,
            },
        })
    }

    /// The warning to give when the connection to the broker is less safe than it should be, naming the variable that made it so.
    #[must_use]
    pub fn warning(&self) -> Option<String> {
        match self.broker.security {
            Security::VerifiedTls => None,
            Security::UnverifiedTls => Some(format!("Warning: the broker's certificate is not checked ({ACCEPT_INVALID_CERTIFICATE_VARIABLE}).")),
            Security::PlainTcp => Some(format!("Warning: the connection to the broker is not encrypted ({WITHOUT_TLS_VARIABLE}).")),
        }
    }
}

/// Whether a variable that takes `true` or `false` is set to `true`, not set counting as `false`.
fn switch(value: Option<String>, variable: &'static str) -> Result<bool, ConfigurationError> {
    match value.as_deref() {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(ConfigurationError::NotTrueOrFalse(variable, value.unwrap_or_default())),
    }
}

/// Why the configuration cannot be used.
///
/// It never holds the password, so it can be shown.
#[derive(Debug, Eq, PartialEq)]
pub enum ConfigurationError {
    MissingAddress,
    Address(DeviceValidationError),
    MissingHost,
    Host(String),
    Port(String),
    HalfCredentials,
    TooLong(&'static str),
    NotTrueOrFalse(&'static str, String),
    CertificateWithoutTls,
}

impl Display for ConfigurationError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingAddress => write!(formatter, "No device address was given: set {ADDRESS_VARIABLE}."),
            Self::Address(error) => write!(formatter, "{ADDRESS_VARIABLE} is not a device address. {error}"),
            Self::MissingHost => write!(formatter, "No broker was given: set {HOST_VARIABLE} to the name or the IP address of its host."),
            Self::Host(host) => write!(
                formatter,
                "{HOST_VARIABLE} must be the name or the IP address of the broker's host, without spaces, and an IPv6 address in brackets, such as [::1], not {host:?}."
            ),
            Self::Port(port) => write!(formatter, "{PORT_VARIABLE} must be a port from 1 to 65535, not {port:?}."),
            Self::HalfCredentials => write!(formatter, "Set both {USERNAME_VARIABLE} and {PASSWORD_VARIABLE} to log in to the broker, or neither."),
            Self::TooLong(variable) => write!(formatter, "{variable} must not be longer than 65,535 bytes."),
            Self::NotTrueOrFalse(variable, value) => write!(formatter, "{variable} must be true or false, not {value:?}."),
            Self::CertificateWithoutTls => write!(
                formatter,
                "{ACCEPT_INVALID_CERTIFICATE_VARIABLE} has no certificate to accept when {WITHOUT_TLS_VARIABLE} is true."
            ),
        }
    }
}

impl Error for ConfigurationError {}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn configured(variables: &[(&str, &str)]) -> Result<Configuration, ConfigurationError> {
        let variables: HashMap<String, String> = variables.iter().map(|&(name, value)| (name.to_owned(), value.to_owned())).collect();
        Configuration::from_environment(|name| variables.get(name).cloned())
    }

    const ADDRESS: (&str, &str) = (ADDRESS_VARIABLE, "AA:BB:CC:DD:EE:FF");
    const HOST: (&str, &str) = (HOST_VARIABLE, "broker.lan");

    #[test]
    fn needs_only_the_address_and_the_host_and_connects_over_verified_tls_on_its_port() {
        assert_eq!(
            configured(&[ADDRESS, HOST]),
            Ok(Configuration {
                address: DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap(),
                broker: Broker {
                    host: BrokerHost::new("broker.lan".to_owned()).unwrap(),
                    port: BrokerPort::parse("8883").unwrap(),
                    credentials: None,
                    security: Security::VerifiedTls,
                },
            })
        );
    }

    #[test]
    fn takes_the_port_and_the_credentials_given() {
        let configuration = configured(&[ADDRESS, HOST, (PORT_VARIABLE, "1884"), (USERNAME_VARIABLE, "gladys"), (PASSWORD_VARIABLE, "s3cret")]).unwrap();
        assert_eq!(configuration.broker.port, BrokerPort::parse("1884").unwrap());
        let credentials = configuration.broker.credentials.expect("credentials");
        assert_eq!((credentials.username(), credentials.password()), ("gladys", "s3cret"));
    }

    #[test]
    fn counts_an_empty_variable_as_not_set() {
        assert_eq!(
            configured(&[ADDRESS, HOST, (PORT_VARIABLE, ""), (USERNAME_VARIABLE, ""), (PASSWORD_VARIABLE, "")]).map(|configuration| configuration.broker.port),
            Ok(BrokerPort::MQTT_OVER_TLS)
        );
        assert_eq!(
            configured(&[ADDRESS, HOST, (ACCEPT_INVALID_CERTIFICATE_VARIABLE, ""), (WITHOUT_TLS_VARIABLE, "")]).map(|configuration| configuration.broker.security),
            Ok(Security::VerifiedTls)
        );
        assert_eq!(configured(&[(ADDRESS_VARIABLE, ""), HOST]), Err(ConfigurationError::MissingAddress));
    }

    #[test]
    fn refuses_a_missing_or_invalid_address_or_host() {
        assert_eq!(configured(&[HOST]), Err(ConfigurationError::MissingAddress));
        assert_eq!(
            configured(&[(ADDRESS_VARIABLE, "00:00:00:00:00:00"), HOST]),
            Err(ConfigurationError::Address(DeviceValidationError::ZeroAddress("00:00:00:00:00:00".to_owned())))
        );
        assert_eq!(configured(&[ADDRESS]), Err(ConfigurationError::MissingHost));
        assert_eq!(
            configured(&[ADDRESS, (HOST_VARIABLE, "broker lan")]),
            Err(ConfigurationError::Host("broker lan".to_owned()))
        );
        let bare_ipv6 = configured(&[ADDRESS, (HOST_VARIABLE, "::1")]).unwrap_err();
        assert_eq!(
            bare_ipv6.to_string(),
            "BSG_001_MQTT_HOST must be the name or the IP address of the broker's host, without spaces, and an IPv6 address in brackets, such as [::1], not \"::1\"."
        );
    }

    fn security(variables: &[(&str, &str)]) -> Result<(Security, BrokerPort), ConfigurationError> {
        configured(&[&[ADDRESS, HOST], variables].concat()).map(|configuration| (configuration.broker.security, configuration.broker.port))
    }

    #[test]
    fn takes_false_as_not_set() {
        assert_eq!(
            security(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, "false"), (WITHOUT_TLS_VARIABLE, "false")]),
            Ok((Security::VerifiedTls, BrokerPort::MQTT_OVER_TLS))
        );
    }

    #[test]
    fn accepts_an_invalid_certificate_over_tls_on_its_port() {
        assert_eq!(
            security(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, "true")]),
            Ok((Security::UnverifiedTls, BrokerPort::MQTT_OVER_TLS))
        );
        assert_eq!(
            security(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, "true"), (WITHOUT_TLS_VARIABLE, "false")]),
            Ok((Security::UnverifiedTls, BrokerPort::MQTT_OVER_TLS))
        );
    }

    #[test]
    fn connects_without_tls_on_the_port_of_mqtt() {
        assert_eq!(security(&[(WITHOUT_TLS_VARIABLE, "true")]), Ok((Security::PlainTcp, BrokerPort::MQTT)));
        assert_eq!(
            security(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, "false"), (WITHOUT_TLS_VARIABLE, "true")]),
            Ok((Security::PlainTcp, BrokerPort::MQTT))
        );
    }

    #[test]
    fn takes_the_port_given_whatever_the_security() {
        let port = BrokerPort::parse("1884").unwrap();
        assert_eq!(security(&[(PORT_VARIABLE, "1884")]), Ok((Security::VerifiedTls, port)));
        assert_eq!(
            security(&[(PORT_VARIABLE, "1884"), (ACCEPT_INVALID_CERTIFICATE_VARIABLE, "true")]),
            Ok((Security::UnverifiedTls, port))
        );
        assert_eq!(security(&[(PORT_VARIABLE, "1884"), (WITHOUT_TLS_VARIABLE, "true")]), Ok((Security::PlainTcp, port)));
    }

    #[test]
    fn refuses_anything_but_true_or_false() {
        for value in ["yes", "TRUE", "1", " true"] {
            assert_eq!(
                security(&[(WITHOUT_TLS_VARIABLE, value)]),
                Err(ConfigurationError::NotTrueOrFalse(WITHOUT_TLS_VARIABLE, value.to_owned()))
            );
            assert_eq!(
                security(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, value)]),
                Err(ConfigurationError::NotTrueOrFalse(ACCEPT_INVALID_CERTIFICATE_VARIABLE, value.to_owned()))
            );
        }
        assert_eq!(
            security(&[(WITHOUT_TLS_VARIABLE, "yes")]).unwrap_err().to_string(),
            "BSG_001_MQTT_WITHOUT_TLS must be true or false, not \"yes\"."
        );
    }

    #[test]
    fn refuses_to_accept_an_invalid_certificate_without_tls() {
        let error = security(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, "true"), (WITHOUT_TLS_VARIABLE, "true")]).unwrap_err();
        assert_eq!(error, ConfigurationError::CertificateWithoutTls);
        assert_eq!(
            error.to_string(),
            "BSG_001_MQTT_ACCEPT_INVALID_CERTIFICATE has no certificate to accept when BSG_001_MQTT_WITHOUT_TLS is true."
        );
    }

    #[test]
    fn warns_only_when_the_connection_is_relaxed() {
        let warning = |variables: &[(&str, &str)]| configured(&[&[ADDRESS, HOST], variables].concat()).unwrap().warning();
        assert_eq!(warning(&[]), None);
        assert_eq!(
            warning(&[(ACCEPT_INVALID_CERTIFICATE_VARIABLE, "true")]).as_deref(),
            Some("Warning: the broker's certificate is not checked (BSG_001_MQTT_ACCEPT_INVALID_CERTIFICATE).")
        );
        assert_eq!(
            warning(&[(WITHOUT_TLS_VARIABLE, "true")]).as_deref(),
            Some("Warning: the connection to the broker is not encrypted (BSG_001_MQTT_WITHOUT_TLS).")
        );
    }

    #[test]
    fn refuses_an_invalid_port() {
        assert_eq!(configured(&[ADDRESS, HOST, (PORT_VARIABLE, "0")]), Err(ConfigurationError::Port("0".to_owned())));
    }

    #[test]
    fn refuses_a_user_name_without_a_password_and_the_reverse() {
        assert_eq!(configured(&[ADDRESS, HOST, (USERNAME_VARIABLE, "gladys")]), Err(ConfigurationError::HalfCredentials));
        assert_eq!(configured(&[ADDRESS, HOST, (PASSWORD_VARIABLE, "s3cret")]), Err(ConfigurationError::HalfCredentials));
    }

    #[test]
    fn never_shows_the_password() {
        let long = "a".repeat(65_536);
        let errors = [
            configured(&[ADDRESS, HOST, (PASSWORD_VARIABLE, "s3cret")]).unwrap_err(),
            configured(&[ADDRESS, HOST, (USERNAME_VARIABLE, "gladys"), (PASSWORD_VARIABLE, &long)]).unwrap_err(),
        ];
        for error in errors {
            assert!(!error.to_string().contains("s3cret") && !error.to_string().contains(&long), "{error}");
        }
        let configuration = configured(&[ADDRESS, HOST, (USERNAME_VARIABLE, "gladys"), (PASSWORD_VARIABLE, "s3cret")]).unwrap();
        assert!(!format!("{configuration:?}").contains("s3cret"));
    }

    #[test]
    fn explains_each_error_with_the_variable_to_set() {
        assert_eq!(ConfigurationError::MissingAddress.to_string(), "No device address was given: set BSG_001_ADDRESS.");
        assert_eq!(
            ConfigurationError::Port("mqtt".to_owned()).to_string(),
            "BSG_001_MQTT_PORT must be a port from 1 to 65535, not \"mqtt\"."
        );
        assert_eq!(
            ConfigurationError::HalfCredentials.to_string(),
            "Set both BSG_001_MQTT_USERNAME and BSG_001_MQTT_PASSWORD to log in to the broker, or neither."
        );
    }
}
