# The MQTT bridge

The bridge connects one BSG-001 to an MQTT broker, and runs until it is stopped.
It reads where its broker is and how to reach it from its environment, as [connecting to the broker](broker.md) explains.
It puts the device into measuring without recording, as [starting the bridge](startup.md) explains, then [reads the device once a minute](readings.md) and publishes its dose rates.
It never gives up on the device: when the device cannot be reached, the bridge tries again, waiting longer after each failure.
What it publishes is meant for Gladys, as [fitting the bridge to Gladys](gladys.md) explains, and [publishing to Gladys](publishing.md) shows.
[Running the bridge](running.md) explains how to build its image, run it next to BlueZ, and what its readings can tell.

> **Warning:** the device is dedicated to the bridge, and starting the bridge erases the records the device holds.
> The bridge stops any recording and keeps the device measuring without recording, as [starting the bridge](startup.md) explains.
