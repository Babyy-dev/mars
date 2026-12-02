pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: calls

    property var act: null
    property var waiting: null
    property bool out: false

    function ask(value: var, done: var): void {
        const superseded = waiting
        waiting = { value: value, done: done }
        if (superseded !== null)
            superseded.done(false, { code: "superseded" })
        if (!out)
            sendWaiting()
    }
    function sendWaiting(): void {
        const next = waiting
        waiting = null
        out = true
        act(next.value, (ok, reply) => calls.answered(next.done, ok, reply))
    }
    function answered(done: var, ok: bool, reply: var): void {
        out = false
        done(ok, reply)
        if (waiting !== null)
            sendWaiting()
    }
}
