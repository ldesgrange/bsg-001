# Starting the bridge

The device is dedicated to the bridge.
When the bridge starts, it puts the device into measuring without recording, whatever state it finds the device in.
It publishes nothing until it has read the device's state back and found it measuring without recording.

> **Warning:** starting the bridge erases the records the device holds.
> A recording run is stopped and a stopped device is started, and starting erases the records of the previous run.
> [Download the records](../../../specs/records.md) with the command line before starting the bridge, and stop the bridge before using the device in any other way.

## A device already measuring without recording

A device that already measures without recording is left as it is.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It measures without recording.
The bridge runs for 2 minutes.
The bridge neither stops nor starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
The device already measures without recording.
```

## A stopped device

A stopped device is started without recording.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
The bridge runs for 2 minutes.
The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Started measuring without recording.
```

## A stopped device holding records

Starting erases the records the device holds, and the bridge logs how many were erased.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped, holding 12 records.
The bridge runs for 2 minutes.
The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Warning: starting a run erases the 12 records the device holds.
Started measuring without recording.
```

## A recording run

A run that records is stopped, then the device is started without recording, which erases the records of the run.
The bridge does not wait for the run to end, and does not defer to whoever started it.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is recording a run of 10 days, holding 12 records.
The bridge runs for 2 minutes.
The bridge stops the device, then starts it.
The device measures without recording, and holds no records.
The bridge logs:

```text
Warning: starting a run erases the 12 records the device holds.
Started measuring without recording.
```

## Failures

The bridge never gives up on the device.
When the device cannot be reached, or a command to it fails, the bridge disconnects, waits, connects again and starts over.
It waits 5 seconds after the first failure, and twice as long after each failure that follows, up to 5 minutes.
It logs a failure when it first happens or changes, not on every attempt, and logs again once the device measures without recording.
Nothing reaches the broker in the meantime: the first message reaches it with the first reading of the device measuring without recording.

### A device out of reach

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
It is out of reach for the first 60 seconds.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 5 |
| 15 |
| 35 |
| 75 |

The device measures without recording, and holds no records.
The bridge logs:

```text
Error: Device AA:BB:CC:DD:EE:FF was not found. Retrying.
Started measuring without recording.
```

The first message reaches the broker at 1:15.

### A device out of reach for a long time

The wait between two attempts stops growing at 5 minutes.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
It is out of reach for the first 1200 seconds.
The bridge runs for 21 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 5 |
| 15 |
| 35 |
| 75 |
| 155 |
| 315 |
| 615 |
| 915 |
| 1215 |

The device measures without recording, and holds no records.
The bridge logs:

```text
Error: Device AA:BB:CC:DD:EE:FF was not found. Retrying.
Started measuring without recording.
```

The first message reaches the broker at 20:15.

### A stop that does not reach the device

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is recording a run of 10 days, holding 12 records.
The first stop command it is sent does not reach it.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 5 |

The bridge stops the device, then starts it.
The device measures without recording, and holds no records.
The bridge logs:

```text
Error: The command did not reach the device. Retrying.
Warning: starting a run erases the 12 records the device holds.
Started measuring without recording.
```

The first message reaches the broker at 0:05.

### A start that does not reach the device

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
The first start command it is sent does not reach it.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 5 |

The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Error: The command did not reach the device. Retrying.
Started measuring without recording.
```

The first message reaches the broker at 0:05.

### A start that does not reach a device holding records

The warning that starting erases the records is logged once, not on every attempt to start.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped, holding 12 records.
The first start command it is sent does not reach it.
The bridge runs for 2 minutes.
The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Warning: starting a run erases the 12 records the device holds.
Error: The command did not reach the device. Retrying.
Started measuring without recording.
```

### Connecting that gets no answer

Connecting has 30 seconds to complete, since Bluetooth may first have to look for the device.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
The first connection to it gets no answer.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 35 |

The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Error: The device did not answer in time. Retrying.
Started measuring without recording.
```

### A start that gets no answer

Every exchange with the device has 10 seconds to complete, so a connection that falls silent is dropped instead of waited on for ever.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
The first start command it is sent gets no answer.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 15 |

The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Error: The device did not answer in time. Retrying.
Started measuring without recording.
```

### A device that does not start

After starting the device, the bridge reads its state back.
A device that still shows another state than measuring without recording has failed to start, and the bridge tries again.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
It ignores the first start command it is sent.
The bridge runs for 2 minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 5 |

The bridge starts the device.
The device measures without recording, and holds no records.
The bridge logs:

```text
Error: The device did not start. Retrying.
Started measuring without recording.
```

The first message reaches the broker at 0:05.

## Stopping the bridge

When the bridge is asked to stop, it logs it, disconnects from the device, then from the broker, and ends.
A device left connected does not advertise, so the app could not find it until the computer's Bluetooth drops the link.
The disconnection has the 10 seconds of any exchange with the device, so the bridge ends within about 10 seconds even when the device does not answer it.
It disconnects whatever it was doing over the connection, even while it puts the device into measuring without recording.

### A stop between two readings

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It measures without recording.
The bridge is asked to stop at 1:30.
The bridge runs for 2 minutes.
The bridge disconnects from the device at 1:30.
The bridge ends at 1:30.
The bridge logs:

```text
The device already measures without recording.
Stopping.
```

### A device that does not answer the disconnection

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It measures without recording.
It does not answer when the bridge disconnects.
The bridge is asked to stop at 1:30.
The bridge runs for 2 minutes.
The bridge ends at 1:40.

### A stop while the device is being started

The bridge does not wait for the start to be answered before it disconnects.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped.
The first start command it is sent gets no answer.
The bridge is asked to stop at 0:05.
The bridge runs for 2 minutes.
The bridge disconnects from the device at 0:05.
The bridge ends at 0:05.
The bridge logs:

```text
Stopping.
```
