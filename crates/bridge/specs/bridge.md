# The MQTT bridge

The bridge connects one BSG-001 to an MQTT broker, and runs until it is stopped.
It is still being built, and for now it publishes nothing.

> **Warning:** the device is dedicated to the bridge, and starting the bridge erases the records the device holds.
> The bridge stops any recording and keeps the device measuring without recording, as [starting the bridge](startup.md) explains.

## Publishing nothing yet

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
The bridge runs for 10 minutes.
Nothing reaches the broker.
