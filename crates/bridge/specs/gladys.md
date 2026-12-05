# Fitting the bridge to Gladys

The bridge publishes for Gladys, through the Home Assistant discovery that the MQTT integration of Gladys reads.
This page records what was tested against Gladys 5.3.6 and Mosquitto 2; [publishing to Gladys](publishing.md) holds the bridge's examples of it.

## What the bridge publishes

The bridge describes the device with each reading, before its values, with one retained discovery message per value, on `homeassistant/sensor/bsg001_<address>/<value>/config`.
`<address>` is the device's address in lower case without its colons, such as `aabbccddeeff`.
Every message names the same device, with `bsg001_<address>` as its identifier, so Gladys groups the values under one device.
The device is named `BSG-001` followed by the name it holds, such as `BSG-001 NAME`, or by the last two bytes of its address, such as `BSG-001 EE:FF`, when it holds no valid name.
The identifier does not depend on the name, so a renamed device is never taken for a new one.

| value | state topic | discovery |
| --- | --- | --- |
| ten-minute average | `bsg-001/<address>/ten-minute-average` | a unit of `µSv/h` and a state class of `measurement`, no device class |
| one-minute rate | `bsg-001/<address>/one-minute-rate` | a unit of `µSv/h` and a state class of `measurement`, no device class |
| battery | `bsg-001/<address>/battery` | a device class of `battery` and a unit of `%` |

Each reading is a plain number in its state topic, such as `0.05`, and is not retained.
The bridge declares the battery only when the device runs on its cells: a device on USB power has no battery in Gladys.

Home Assistant has no device class for a dose rate, and shows the unit of a sensor without one, so the dose rates are declared as Home Assistant expects them.
A category and a unit for dose rates in Gladys are to be discussed with its authors.

## How Gladys shows it

- Gladys lists the device in the discovery tab of its MQTT integration, and the user adds it once; Gladys saves no reading before that.
- Gladys has no category and no unit for a dose rate, so each dose rate becomes a generic sensor shown as a bare number, such as `0.07`, and `0.00` shows as `0`.
- The battery becomes a battery sensor, shown with its icon as `40 %`.
- Gladys ignores any value that is not a number, such as `USB powered` or an empty message, and keeps showing the last one, which is why a device on USB power declares no battery.
- Gladys stamps each value with the time it receives it; a discovered sensor cannot carry the time it was measured.
- Gladys saves every value it receives, even one equal to the last, so a value published each minute shows that readings keep coming.

## Restarts and silence

- After Gladys restarts, the retained discovery messages list the device again, and the readings of an added device keep arriving.
- After the broker restarts, Gladys connects again by itself and the readings resume.
- Gladys ignores the availability of a discovered device, so it shows no device as offline.
- The only sign of a silent sensor is a "no recent value" badge, once its last value is older than a number of hours set in the system settings of Gladys, 48 by default.
- A retained reading would reach Gladys again after a restart, stamped as new, so readings are not retained.
