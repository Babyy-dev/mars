# bluetooth

`bluetooth` (INTERFACE 3.8) reads the adapter and devices from BlueZ's object manager
on the system bus (`util/objmgr.rs`), as the bar's Bluetooth source and the Bluetooth panel show
them. `view.rs` is ported from `panels/bluetooth/bluez.py` (`kind`), `look.py` (glyphs,
`battery`), `panel.py` (`read`, `draw_main`, `draw_lists`, `device_row`), `pages.py`
(`draw_details`) and the bar's Bluetooth source. Golden-tested by `goldens/make_net.py` →
`goldens/bluetooth.jsonl` (the panel's and the bar's own code over made-up BlueZ objects).

## Reading

GetManagedObjects with NO_AUTO_START (asking never starts bluetoothd) and BlueZ's signals.

## Acting (actions.rs, agent.rs; bluetooth/actions.py)

A core that may act exports `org.bluez.Agent1` at `/dev/marsian/shell/bluetooth_agent` once and
registers it (`KeyboardDisplay`) only around a pairing it started, as the Python did; it answers
only bluetoothd's name owner and only for that device. It discovers (SetDiscoveryFilter
`DuplicateData: false`, then StartDiscovery) while `bluetooth` is shown and the adapter is on,
and stops when the panel goes.

- Pair, then Trusted, then Connect, one pairing at a time. Calling it off (prompt.cancel, the
  panel closing) sends CancelPairing, and a pairing still registering its agent never sends Pair.
- Prompts `bt.confirm`, `bt.pin`, `bt.passkey` wait for prompt.answer; `bt.pin_shown` and
  `bt.passkey_shown` are only shown (BlueZ is answered at once) and go when the pairing ends.
  With the panel hidden BlueZ gets `Canceled "the panel closed"`; authorisation is granted.
- Rows carry `busy` (connecting, disconnecting, pairing) and Python's words for a failure for 8 s
  (`error`); those replies are `{connected|disconnected|paired, error?}`. Power and forget
  failures answer `failed` and stand as `error` in the state for 8 s.
- The front door's `send bluetooth connect|disconnect|pair|forget NAME` finds the device by name or
  address (case-insensitive) and does what a click does.

## Sounds

`device-added` / `device-removed` when any device's Connected turns true / false, on any
adapter; the first mirror after the module starts (or after bluetoothd went away) is only the
baseline.

## Python behaviour copied

- A device's name is Python's `or` chain: Alias, else Name, else Address, else "?" (the bar
  says "a device", `bluetooth.paired` says "Device").
- The panel reads the first powered adapter (else the first); its devices are those on that
  adapter. The bar's devices are every connected one, on any adapter.
- The other devices keep their order until the set of them changes; then they are put in path
  order and sorted nearest first by RSSI with a stable sort, as Python's is (draw_lists).
- A device's battery is a number (`battery`, as BlueZ last reported it) with the shared charge fields
  (`util/charge.rs`); the ui draws the mark and the percent.
- The details pages walk every paired device in path order; the rows put the connected ones
  first, so the goldens compare the pages by path.
