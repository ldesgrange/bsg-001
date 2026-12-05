# Running the bridge

This page tells how to build the bridge, run it next to BlueZ, and what to expect from it once it runs.
It holds no example: what it says about the host and the image was checked by hand, and it says what was not.

> **Warning:** the device is dedicated to the bridge, and starting the bridge erases the records the device holds.
> [Download the records](../../../specs/records.md) with the command line before the first start.
> Stop the bridge before using the device with the command line or the app, since both would fight the bridge over it.
> [Starting the bridge](startup.md) tells what the bridge does to the device.

## Getting the image

Each release publishes the image `ghcr.io/ldesgrange/bsg-001-bridge`, tagged with its version and `latest`, for Linux x86_64 only; arm64, such as a Raspberry Pi, is neither built nor tested.
`docker pull ghcr.io/ldesgrange/bsg-001-bridge:0.0.2` fetches it, and `gh attestation verify oci://ghcr.io/ldesgrange/bsg-001-bridge:0.0.2 --repo ldesgrange/bsg-001` checks that the repository's release workflow built it.
The image runs the bridge as an unprivileged user on Debian 13 (distroless), and holds the CA certificates the bridge checks its broker against.

`mise run bridge-image` builds the same image locally from `crates/bridge/Containerfile`, as `bsg-001-bridge:latest`, with Podman, or with Docker when Podman is not installed.
Without a container, `cargo build --locked --release --package bsg-001-bridge` builds `target/release/bsg-001-bridge`.
It needs `libssl-dev` and `pkg-config` to build, and OpenSSL 3 to run.

## Running it

The bridge reads its configuration from environment variables, as [connecting to the broker](broker.md) explains.
It reaches BlueZ through the host's D-Bus system socket, mounted into the container at the same path.
It needs no device node, no privilege, no capability and no host network for Bluetooth.

With rootless Podman, the user the bridge runs as must be the host user who runs Podman, since D-Bus checks the user as the host sees it:

```bash
podman run --detach --name bsg-001-bridge --restart on-failure \
  --userns=keep-id --user "$(id -u):$(id -g)" \
  -v /run/dbus/system_bus_socket:/run/dbus/system_bus_socket \
  -e BSG_001_ADDRESS=AA:BB:CC:DD:EE:FF \
  -e BSG_001_MQTT_HOST=broker.example \
  -e BSG_001_MQTT_USERNAME=bsg-001 -e BSG_001_MQTT_PASSWORD \
  ghcr.io/ldesgrange/bsg-001-bridge:0.0.2
```

Without those two options, the bridge cannot talk to BlueZ: it logs that it did not receive a reply, and tries again forever.
Rootless Podman does not start the container again after the host reboots, unless the user service `podman-restart.service` is enabled or the container runs under systemd, through Quadlet for instance.

With rootful Docker, the bridge must run as a user the host knows, such as `nobody` (65534 on Debian), since D-Bus disconnects a client whose user the host does not know.
The image's own user, 65532, is no user on most hosts: the bridge then logs that it did not receive a reply, and tries again forever.

```bash
docker run --detach --name bsg-001-bridge --restart unless-stopped \
  --user 65534:65534 \
  -v /run/dbus/system_bus_socket:/run/dbus/system_bus_socket \
  -e BSG_001_ADDRESS=AA:BB:CC:DD:EE:FF \
  -e BSG_001_MQTT_HOST=broker.example \
  -e BSG_001_MQTT_USERNAME=bsg-001 -e BSG_001_MQTT_PASSWORD \
  ghcr.io/ldesgrange/bsg-001-bridge:0.0.2
```

`-e BSG_001_MQTT_PASSWORD` without a value passes the password from the environment of the shell, so it does not appear in the command line.
Export it in that shell first, as any other variable given with a bare `-e NAME`: one that is not exported does not reach the bridge.
Whoever can run `docker inspect` or `podman inspect` on the host can still read it, as any variable of the container.

With Docker Compose, the same container is described in a `compose.yaml`:

```yaml
services:
  bsg-001-bridge:
    image: ghcr.io/ldesgrange/bsg-001-bridge:0.0.2
    user: "65534:65534"
    restart: unless-stopped
    stop_grace_period: 15s
    volumes:
      - /run/dbus/system_bus_socket:/run/dbus/system_bus_socket
    environment:
      BSG_001_ADDRESS: AA:BB:CC:DD:EE:FF
      BSG_001_MQTT_HOST: broker.example
      BSG_001_MQTT_USERNAME: bsg-001
      BSG_001_MQTT_PASSWORD: ${BSG_001_MQTT_PASSWORD:?set BSG_001_MQTT_PASSWORD}
```

Compose takes the password from the environment of the shell, or from a `.env` file next to `compose.yaml` holding `BSG_001_MQTT_PASSWORD=...`.
Make that file readable by its owner only, with `chmod 600 .env`.
Without the password, Compose refuses to start the container and names the variable.
A broker that listens on the host's own network, such as the Mosquitto that Gladys starts with host networking, is reached with `network_mode: host` and `BSG_001_MQTT_HOST: localhost`, and with `BSG_001_MQTT_WITHOUT_TLS: "true"` when it listens without TLS on port 1883; this is inferred, not tested.
A Docker daemon that remaps users (`userns-remap`) needs the user inside the container to map to the host user, as with rootless Podman, since D-Bus checks the user as the host sees it.
A broker whose certificate a private CA signed is trusted with `-v /path/to/ca.crt:/ca.crt:ro -e SSL_CERT_FILE=/ca.crt`.

Give the bridge a restart policy.
It recovers by itself from a device or a broker out of reach, but a panic ends it with exit code 101, and only its service manager starts it again.
`podman stop` or `docker stop` sends it SIGTERM: it logs `Stopping.`, disconnects from the device, then from the broker, and ends with exit code 0, as [stopping the bridge](startup.md#stopping-the-bridge) shows.
A device left connected does not advertise, so the app cannot find it until the link drops.
Disconnecting from a device that does not answer can take up to 10 seconds, which is also the default time Podman and Docker give a container before they kill it.
Give the bridge more time to stop: `--stop-timeout 15` on `podman run` or `docker run`, `-t 15` on `podman stop` or `docker stop`, or `stop_grace_period: 15s` as in the Compose file above.
A configuration error ends it with exit code 1, and the restart policies above then start it again and again, logging the same error each time.
Check the logs after the first start, with `podman logs bsg-001-bridge` or `docker logs bsg-001-bridge`.

## The host

| requirement | status |
| --- | --- |
| BlueZ running on the host, reached through `/run/dbus/system_bus_socket` | verified with rootless Podman 4.3.1 on a Debian 12 host |
| the user inside the container is the host user, with `--userns=keep-id --user <uid>:<gid>` under rootless Podman | verified |
| no device node, privilege, capability or host network for Bluetooth | verified |
| a private CA given with `SSL_CERT_FILE` | verified |
| the image's default user, 65532, under rootful Docker | fails on a host where 65532 is no user: D-Bus disconnects it, as a BlueZ call made from the host as that user shows |
| a host user, `nobody` (65534), under rootful Docker | a BlueZ call made from the host as that user succeeds; the bridge running as it is not yet verified |
| `--group-add <gid of the host's bluetooth group>` on a host whose D-Bus policy lets only that group talk to BlueZ | inferred, not tested: Debian lets any user talk to BlueZ |

## Topics and discovery

The topics, the discovery messages and the payloads are listed in [what the bridge publishes](gladys.md#what-the-bridge-publishes), and [publishing to Gladys](publishing.md) shows them in examples.

## Battery

The bridge reports the battery's charge while the device runs on its cells, and declares no battery when it runs on USB power, as [fitting the bridge to Gladys](gladys.md) explains.
A device on USB power with cells fitted is untested and unsupported.

## Missing readings

The minutes missed while the device or the broker is out of reach are never sent later: the readings resume with the next minute once both are back.
When the device started a new session meanwhile, such as after it lost power and came back stopped, the readings resume as after a start, about two and eleven minutes later, as [reading the device once a minute](readings.md) explains.
A sudden forward jump of the host's clock, such as NTP setting the time after boot on a host without a real-time clock, can be taken as a new session too, and holds the readings back the same way.
Start the bridge once the host's clock is set, after `time-sync.target` under systemd for instance.
Gladys marks no device as offline; it shows only a "no recent value" badge, once a value is older than 48 hours by default, as [fitting the bridge to Gladys](gladys.md) explains.

## What the readings can tell

After each start, the first one-minute rate comes about two minutes later and the first ten-minute average about eleven minutes later, as [reading the device once a minute](readings.md) explains.
The one-minute rate is coarse: at background it jumps between 0.00 and 0.50 µSv/h, so an alert on it would fire on noise.
Base alerts on the ten-minute average instead.
