# Account in Settings

## 2027-01-02 · Retrying an interrupted sign-out

A computer can lose its connection after asking to leave an email account.
Until the engine confirms the outcome, Account shows **Retry sign-out**.
Devices and Privacy show that sign-out is pending. A pending computer has no
sign-in controls or cached device list. An unsuccessful refresh keeps those
restrictions in place.

Reconnect and choose **Retry sign-out** in Account. The confirmation keeps
local data. Deleting data is unavailable during a retry. Cancelling the
dialog leaves the departure pending. A successful refresh after departure
restores the available sign-in choices. If the account changed on another
computer, the engine may still need confirmation from a remaining member.
Retrying alone cannot provide that confirmation.

The engine owns the pending record across restarts. The window uses the
account and device replies, including a pending reply that arrives between
those two reads. It cannot infer completion from a closed connection.

The [account adapter tests](../../../crates/shell/tests/account_engine.rs)
cover disconnection and the two reads. The [Settings tests](../../../crates/shell/tests/settings_account.rs)
cover cancellation and retry with data retained.
