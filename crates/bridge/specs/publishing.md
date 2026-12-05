# Publishing to Gladys

The bridge publishes what [fitting the bridge to Gladys](gladys.md) found Gladys to read: Home Assistant discovery, then plain numbers.
`<address>` in a topic is the device's address in lower case without its colons, so a device at `AA:BB:CC:DD:EE:FF` publishes as `aabbccddeeff`.

With each reading of a minute not read before, the bridge first describes the device again, with one retained discovery message per value.
Gladys has no message telling that it restarted, and a broker that restarts may have lost what it retained, so describing the device again each minute is how both find it, and repeating it is harmless.
It then publishes the values of that minute that can be trusted, each a plain number on its own state topic, not retained, so a restart of Gladys never shows an old reading as new.

The battery level is a percentage, published while the device runs on its cells.
It is not built from pulses, so it is published from the first reading on, while the dose rates are held back as [reading the device once a minute](readings.md) explains.
A device on USB power has no battery level: the bridge publishes an empty retained message on the topic that described its battery, which removes it, and publishes no battery level.

The bridge publishes nothing about whether the device can be reached, since Gladys ignores it.

Times are minutes and seconds after the bridge starts.

## A device on its cells

### A device on its cells, measuring for half an hour

A battery sensor of 198 is a charge of 40%, as [reading the device](../../../specs/reading.md) explains.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is named "NAME".
It has measured without recording for 30 minutes.
It counts 1 pulse a minute.
Its battery sensor reads 198.

### The messages of a minute

[A device on its cells, measuring for half an hour](#a-device-on-its-cells-measuring-for-half-an-hour)

The bridge runs for 12 minutes.
At 11:03, the bridge publishes:

| topic | retained | payload |
| --- | --- | --- |
| `homeassistant/sensor/bsg001_aabbccddeeff/ten-minute-average/config` | yes | `{"name":"Ten-minute average dose rate","unique_id":"bsg001_aabbccddeeff_ten-minute-average","state_topic":"bsg-001/aabbccddeeff/ten-minute-average","unit_of_measurement":"µSv/h","state_class":"measurement","device":{"identifiers":["bsg001_aabbccddeeff"],"name":"BSG-001 NAME","model":"BSG-001"}}` |
| `homeassistant/sensor/bsg001_aabbccddeeff/one-minute-rate/config` | yes | `{"name":"One-minute dose rate","unique_id":"bsg001_aabbccddeeff_one-minute-rate","state_topic":"bsg-001/aabbccddeeff/one-minute-rate","unit_of_measurement":"µSv/h","state_class":"measurement","device":{"identifiers":["bsg001_aabbccddeeff"],"name":"BSG-001 NAME","model":"BSG-001"}}` |
| `homeassistant/sensor/bsg001_aabbccddeeff/battery/config` | yes | `{"name":"Battery","unique_id":"bsg001_aabbccddeeff_battery","state_topic":"bsg-001/aabbccddeeff/battery","device_class":"battery","unit_of_measurement":"%","device":{"identifiers":["bsg001_aabbccddeeff"],"name":"BSG-001 NAME","model":"BSG-001"}}` |
| `bsg-001/aabbccddeeff/ten-minute-average` | no | `0.50` |
| `bsg-001/aabbccddeeff/one-minute-rate` | no | `0.50` |
| `bsg-001/aabbccddeeff/battery` | no | `40` |

### The battery from the first reading

[A device on its cells, measuring for half an hour](#a-device-on-its-cells-measuring-for-half-an-hour)

The bridge runs for 12 minutes.
The bridge publishes its first battery level at 0:00.
The bridge publishes its first one-minute rate at 2:03.

## A device on USB power

A battery sensor below 150 means the device has no cells and runs on USB power.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is named "NAME".
It has measured without recording for 30 minutes.
It counts 1 pulse a minute.
Its battery sensor reads 99.
The bridge runs for 12 minutes.
At 11:03, the bridge publishes:

| topic | retained | payload |
| --- | --- | --- |
| `homeassistant/sensor/bsg001_aabbccddeeff/ten-minute-average/config` | yes | `{"name":"Ten-minute average dose rate","unique_id":"bsg001_aabbccddeeff_ten-minute-average","state_topic":"bsg-001/aabbccddeeff/ten-minute-average","unit_of_measurement":"µSv/h","state_class":"measurement","device":{"identifiers":["bsg001_aabbccddeeff"],"name":"BSG-001 NAME","model":"BSG-001"}}` |
| `homeassistant/sensor/bsg001_aabbccddeeff/one-minute-rate/config` | yes | `{"name":"One-minute dose rate","unique_id":"bsg001_aabbccddeeff_one-minute-rate","state_topic":"bsg-001/aabbccddeeff/one-minute-rate","unit_of_measurement":"µSv/h","state_class":"measurement","device":{"identifiers":["bsg001_aabbccddeeff"],"name":"BSG-001 NAME","model":"BSG-001"}}` |
| `homeassistant/sensor/bsg001_aabbccddeeff/battery/config` | yes |  |
| `bsg-001/aabbccddeeff/ten-minute-average` | no | `0.50` |
| `bsg-001/aabbccddeeff/one-minute-rate` | no | `0.50` |

The bridge publishes no battery level.

## The device's name

Gladys shows the device as `BSG-001` followed by the name the device holds, the label that follows `BLE_Gamma:` in the name it advertises, as [setting the device name](../../../specs/set-name.md) explains.
The bridge reads that name each time it connects to the device, so a device renamed while the bridge is stopped or the device is out of reach shows its new name once the bridge connects again.
The identifiers of the device and of its values stay those of its address, so a renamed device keeps its sensors in Gladys.

### A device without a valid name

A device that holds no valid name is named after the last two bytes of its address, in upper case.

A BSG-001 at address "aa:bb:cc:dd:ee:ff" is nearby.
It holds no valid name.
The bridge runs for 2 minutes.
The bridge names the device in Gladys:

| from | name |
| --- | --- |
| 0:00 | BSG-001 EE:FF |

### A device renamed while out of reach

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is named "NAME".
It is out of reach from 3:00 to 6:00.
It is renamed "HOME" at 4:00.
The bridge runs for 10 minutes.
The bridge names the device in Gladys:

| from | name |
| --- | --- |
| 0:00 | BSG-001 NAME |
| 8:18 | BSG-001 HOME |

### A name query that gets no answer

Asking the device its name can fail like any other command: the bridge disconnects, waits and starts over.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is named "NAME".
It measures without recording.
The first query of its name gets no answer.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 15 |

The bridge logs:

```text
Error: The device did not answer in time. Retrying.
The device already measures without recording.
```

The bridge names the device in Gladys:

| from | name |
| --- | --- |
| 0:15 | BSG-001 NAME |

## The broker out of reach

A message the broker does not take is dropped, never kept to be published later, so a reading never reaches Gladys late, stamped with the wrong time.
The bridge logs that the broker cannot be reached once, and once that it can again, not for every message it drops.
The device does not depend on the broker: the bridge goes on reading it once a minute.

[A device on its cells, measuring for half an hour](#a-device-on-its-cells-measuring-for-half-an-hour)

The broker is out of reach from 11:30 to 13:30.
The bridge runs for 15 minutes.
From 11:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 11:03 | 0.50 | 0.50 |
| 14:03 | 0.50 | 0.50 |

The bridge connects to the device only once.
The bridge logs:

```text
The device already measures without recording.
Error: The broker cannot be reached. Dropping the readings until the broker takes them again.
Publishing to the broker again.
```
