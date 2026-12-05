# Connecting to the broker

The bridge reads its configuration from environment variables when it starts.
A variable set but empty counts as not set.
A configuration error stops the bridge before it connects, with a message naming the variable to fix.

## The variables

| variable | default | what it sets |
| --- | --- | --- |
| `BSG_001_ADDRESS` | none: it must be set | the address of the device, such as `AA:BB:CC:DD:EE:FF` |
| `BSG_001_MQTT_HOST` | none: it must be set | the name or the IP address of the broker's host, with an IPv6 address in brackets, such as `[::1]` |
| `BSG_001_MQTT_PORT` | `8883` with TLS, `1883` without | the port the broker listens on, from 1 to 65535 |
| `BSG_001_MQTT_USERNAME` | none: the bridge does not log in | the user name the bridge logs in with |
| `BSG_001_MQTT_PASSWORD` | none: the bridge does not log in | the password the bridge logs in with |
| `BSG_001_MQTT_ACCEPT_INVALID_CERTIFICATE` | `false` | `true` accepts a certificate the bridge cannot check |
| `BSG_001_MQTT_WITHOUT_TLS` | `false` | `true` connects without TLS |

The user name and the password go together: set both to log in, or neither.
Neither may be longer than the 65,535 bytes MQTT allows.
The password is never shown, not in an error nor in a log.

## TLS

The bridge connects to the broker over TLS by default, through the system's OpenSSL.
It accepts the broker's certificate only when the system's certificate store trusts it and it matches the host the bridge connects to.
Otherwise it refuses the connection, and tries again later as it does whenever the broker cannot be reached.
Its log then gives the reason OpenSSL gave, such as a certificate that failed to verify.
A host given as an IP address matches a certificate made for that address, so `[::1]` matches one made for the IP address `::1`.

`BSG_001_MQTT_ACCEPT_INVALID_CERTIFICATE=true` keeps TLS but accepts any certificate, such as a self-signed or expired one, or one made for another host.
The connection is still encrypted, but the bridge can no longer tell its broker from another.

`BSG_001_MQTT_WITHOUT_TLS=true` connects without TLS, so the password and the readings cross the network in the clear.

Each of the two variables takes `true` or `false`, and any other value is a configuration error, such as `BSG_001_MQTT_WITHOUT_TLS must be true or false, not "yes".`
Setting both to `true` is a configuration error too, since without TLS there is no certificate to accept.

When the bridge starts in either of these modes, it writes one warning to its standard error before it connects:

- `Warning: the broker's certificate is not checked (BSG_001_MQTT_ACCEPT_INVALID_CERTIFICATE).`
- `Warning: the connection to the broker is not encrypted (BSG_001_MQTT_WITHOUT_TLS).`

The bridge's examples run against a fake broker that knows nothing of TLS, so this page holds no example.
