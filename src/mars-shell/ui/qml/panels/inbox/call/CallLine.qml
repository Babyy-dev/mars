pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: line

    required property var call
    required property var cameraNote
    required property real now
    required property string service
    readonly property bool group: !!call.group
    readonly property string kind: group ? (call.video ? "Group video call" : "Group voice call") : (call.video ? "Video call" : "Voice call")
    readonly property string brief: call.state === "active" ? Format.clock(now - (call.since ?? now)) : stateWords()
    readonly property string text: [stateWords(), call.state === "active" && call.muted ? "muted" : "", cameraNote?.line ?? ""].filter(part => part !== "").join(" · ")

    function inCall(): int {
        return 1 + (call.people ?? []).filter(person => person[2] === "connected").length
    }
    function stateWords(): string {
        if (call.state === "ringing")
            return `Incoming ${kind.toLowerCase()} · ${service}`
        if (call.state === "calling")
            return "Calling…"
        if (call.state === "connecting")
            return "Connecting…"
        const elapsed = Format.clock(now - (call.since ?? now))
        return group ? `${kind} · ${inCall()} in the call · ${elapsed}` : `${kind} · ${elapsed}`
    }
}
