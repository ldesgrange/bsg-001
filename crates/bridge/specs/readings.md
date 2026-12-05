# Reading the device once a minute

The device counts pulses in the minutes of its own measuring time.
Both values it reports change only when one of those minutes ends: the one-minute rate holds the pulses of the last complete minute, and the ten-minute average those of the last ten.
So the bridge keeps one connection to the device, reads it once in each of its minutes, a few seconds after the minute begins, and publishes:

- the ten-minute average dose rate, in µSv/h;
- the one-minute dose rate, in µSv/h, which is coarse: at background it jumps between 0.00 and 0.50.

It works out each wait from the reading before it, as the time left until the device's next minute plus 3 seconds, so the clock of the computer and that of the device cannot drift apart.
It publishes the values of each minute, even when they have not changed, and never publishes a minute twice, late, or out of order.

Holding the connection open shows no sign of causing false pulses.
Over 5 hours each, a real device counted 45 pulses with nothing connected and 53 with a connection held open and a read every minute.
Chance alone often gives a difference that large at these counts, so the test rules out only an effect larger than about three quarters of the background.

The examples below describe the dose rates published by their meaning; [publishing to Gladys](publishing.md) shows the topics and the messages.
Times are minutes and seconds after the bridge starts.

## What can be trusted after a start

The device keeps counting pulses while it is stopped, and the first minute after it starts holds all of them.
So the bridge trusts a value only when every minute it covers began after the first minute the bridge read of the session.
It publishes no one-minute rate for that first minute nor the next, and no ten-minute average until ten more minutes have passed.
This holds whether the bridge started the device, found it already measuring, or noticed that it started a new session.

### A stopped device the bridge starts

Without this rule, the bridge would publish a one-minute rate of 20.50 µSv/h at 1:03, built from the pulses counted while the device was stopped, and a ten-minute average that holds them until 10:03.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It is stopped, having counted 40 pulses since it stopped.
It counts 1 pulse a minute.
The bridge runs for 12 minutes.
The bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 2:03 | — | 0.50 |
| 3:03 | — | 0.50 |
| 4:03 | — | 0.50 |
| 5:03 | — | 0.50 |
| 6:03 | — | 0.50 |
| 7:03 | — | 0.50 |
| 8:03 | — | 0.50 |
| 9:03 | — | 0.50 |
| 10:03 | — | 0.50 |
| 11:03 | 0.50 | 0.50 |

### A device the bridge finds measuring

The bridge cannot tell how long ago the device started, so it applies the same rule.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It has measured without recording for 30 minutes.
It counts 1 pulse a minute.
The bridge runs for 12 minutes.
The bridge publishes its first one-minute rate at 2:03.
The bridge publishes its first ten-minute average at 11:03.

## Once a device minute

### A device measuring for half an hour

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It has measured without recording for 30 minutes.
It counts 1 pulse a minute.
The bridge runs for 12 minutes.

### Consecutive minutes

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It counts 5 more pulses in the minute from 13:00.
The bridge runs for 4 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 13:03 | 0.50 | 0.50 |
| 14:03 | 0.75 | 3.00 |
| 15:03 | 0.75 | 0.50 |

The bridge connects to the device only once.

### Unchanged values

The values of every minute are published, even when they repeat those of the minute before.

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

The bridge runs for 3 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 13:03 | 0.50 | 0.50 |
| 14:03 | 0.50 | 0.50 |

### A duplicate read

Bluetooth can hand the bridge a reading it already had, such as an extra reply left over from an earlier read.
The bridge discards a reading of a minute it has already published, and reads the device again 5 seconds later.
That second read brings the minute the bridge was waiting for, which it publishes, then it waits for the next minute from it as usual.

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It answers the read at 13:03 with the same reading as the read before.
The bridge runs for 4 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 13:08 | 0.50 | 0.50 |
| 14:03 | 0.50 | 0.50 |
| 15:03 | 0.50 | 0.50 |

The bridge logs:

```text
The device already measures without recording.
```

### A duplicate read twice in a row

The bridge reads again only once.
When the second read brings a duplicate too, the bridge discards it and waits for the next minute from it.
That wait can make it miss a minute, which it logs, without making up the values of the minute it missed.

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It answers the reads at 13:03 and 13:08 with the same reading as the read before them.
The bridge runs for 4 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 14:08 | 0.50 | 0.50 |
| 15:03 | 0.50 | 0.50 |

The bridge logs:

```text
The device already measures without recording.
Missed the readings of 1 device minute.
```

## Failures

Every exchange with the device, a query and its reply, a command, or a disconnection, has 10 seconds to complete.
A read that fails or does not complete in time means the connection is lost, even when Bluetooth does not say so.
The bridge then disconnects, and reconnects as [it starts](startup.md): it waits 5 seconds after the first failure and twice as long after each failure that follows, up to 5 minutes, logs each failure once, when it first happens or changes, and puts the device back into measuring without recording.
It then goes on reading the device once a minute.
The failures end only once a read succeeds again: a connection that is lost each time before its first read is one failure that goes on, with longer and longer waits.
It publishes nothing about the minutes it missed, and logs how many there were.

### A read that fails

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It is out of reach from 13:00 to 13:05.
The bridge runs for 4 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 13:08 | 0.50 | 0.50 |
| 14:03 | 0.50 | 0.50 |
| 15:03 | 0.50 | 0.50 |

The bridge neither stops nor starts the device.
The bridge logs:

```text
The device already measures without recording.
Error: The connection to the device was lost. Retrying.
The device already measures without recording.
```

### A read that does not complete

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It stops answering from 13:00 to 13:15.
The bridge runs for 3 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 13:18 | 0.50 | 0.50 |
| 14:03 | 0.50 | 0.50 |

The bridge logs:

```text
The device already measures without recording.
Error: The device did not answer in time. Retrying.
The device already measures without recording.
```

### Skipped minutes

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It is out of reach from 12:30 to 15:00.
The bridge runs for 5 more minutes.
From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 15:38 | 0.50 | 0.50 |
| 16:03 | 0.50 | 0.50 |

The bridge logs:

```text
The device already measures without recording.
Error: The connection to the device was lost. Retrying.
Error: Device AA:BB:CC:DD:EE:FF was not found. Retrying.
The device already measures without recording.
Missed the readings of 2 device minutes.
```

### A connection lost before each first read

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

From 13:00 to 15:00, each connection to it is lost after two answers.
The bridge runs for 5 more minutes.
The bridge tries to reach the device at these times after it starts:

| elapsed seconds |
| --- |
| 0 |
| 788 |
| 798 |
| 818 |
| 858 |
| 938 |

From 12:00, the bridge publishes:

| at | ten-minute average | one-minute rate |
| --- | --- | --- |
| 12:03 | 0.50 | 0.50 |
| 15:38 | 0.50 | 0.50 |
| 16:03 | 0.50 | 0.50 |

The bridge logs:

```text
The device already measures without recording.
Error: The connection to the device was lost. Retrying.
The device already measures without recording.
Missed the readings of 2 device minutes.
```

### A device stopped while out of reach

A device found stopped after a reconnect is started again, and its new session is trusted as after any start.
A device that lost power comes back this way too: a real device came back stopped, with its measuring time at 0 and its clock and logging setup cleared.

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It is out of reach from 13:30 to 15:00.
It is stopped at 14:00.
The bridge runs for 16 more minutes.
The bridge starts the device.
From 15:00, the bridge publishes its first one-minute rate at 17:21.
From 15:00, the bridge publishes its first ten-minute average at 26:21.

## New sessions

Starting the device resets its measuring time, except the days, so a device minute earlier than the last one read means that the device started a new session.
The bridge logs it, makes sure the device still measures without recording, and trusts the new session as after any start.

### A restarted device

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

Its session restarts at 13:30.
The bridge runs for 14 more minutes.
From 14:00, the bridge publishes its first one-minute rate at 15:33.
From 14:00, the bridge publishes its first ten-minute average at 24:33.
The bridge logs:

```text
The device already measures without recording.
The device started a new session.
```

### A device stopped while the bridge runs

The bridge does not defer to changes made to the device while it runs.
When it reads that the device is stopped, it logs it, starts the device again over the same connection, and trusts the new session as after any start.

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It is stopped at 13:30.
The bridge runs for 15 more minutes.
The bridge starts the device.
The bridge connects to the device only once.
From 14:00, the bridge publishes its first one-minute rate at 16:06.
From 14:00, the bridge publishes its first ten-minute average at 25:06.
The bridge logs:

```text
The device already measures without recording.
The device stopped measuring.
Started measuring without recording.
```

### A device that falls silent while the bridge starts it again

Putting the device back into service has the same 10 seconds for each exchange as a read, so a link that falls silent then is taken as lost too.

[A device measuring for half an hour](#a-device-measuring-for-half-an-hour)

It is stopped at 13:30.
The first start command it is sent gets no answer.
The bridge runs for 15 more minutes.
The bridge starts the device.
From 14:00, the bridge publishes its first one-minute rate at 16:21.
From 14:00, the bridge publishes its first ten-minute average at 25:21.
The bridge logs:

```text
The device already measures without recording.
The device stopped measuring.
Error: The device did not answer in time. Retrying.
Started measuring without recording.
```

### A restart nobody saw

A device restarted while out of reach can come back with a measuring time already longer than the last one read, so its minutes do not go back.
The bridge also compares how many minutes the device counted since the last reading with how many passed on the computer.
When the device counted at least two minutes fewer, it started a new session.
A real device confirmed it: stopped and started again between two readings, it counted 3 minutes where the computer counted 9.
Readings two minutes apart in the same session stayed within the allowance.

A BSG-001 at address "AA:BB:CC:DD:EE:FF" is nearby.
It has measured without recording for 5 minutes.
It counts 1 pulse a minute.
It is out of reach from 3:30 to 20:00.
Its session restarts at 3:40.
The bridge runs for 36 minutes.
From 24:00, the bridge publishes its first one-minute rate at 25:43.
From 24:00, the bridge publishes its first ten-minute average at 34:43.
The bridge logs:

```text
The device already measures without recording.
Error: The connection to the device was lost. Retrying.
Error: Device AA:BB:CC:DD:EE:FF was not found. Retrying.
The device already measures without recording.
The device started a new session.
```
