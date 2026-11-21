pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: line

    required property var call
    required property real now
    required property string service
    readonly property bool group: !!call.group
    readonly property string kind: group ? (call.video ? "Group video call" : "Group voice call") : (call.video ? "Video call" : "Voice call")
    readonly property string cameraNote: call.camera_note === "off" ? "camera switched off (Fn+F11)"
                                       : call.camera_note === "silent" ? "your camera isn't giving a picture" : ""
    readonly property string brief: call.state === "active" ? clock(now - (call.since ?? now)) : stateWords()
    readonly property string text: [stateWords(), call.state === "active" && call.muted ? "muted" : "", cameraNote].filter(part => part !== "").join(" · ")

    function clock(seconds: real): string {
        const whole = Math.max(0, Math.floor(seconds))
        const hours = Math.floor(whole / 3600)
        const minutes = Math.floor(whole % 3600 / 60)
        const rest = String(whole % 60).padStart(2, "0")
        return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`
    }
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
        const elapsed = clock(now - (call.since ?? now))
        return group ? `${kind} · ${inCall()} in the call · ${elapsed}` : `${kind} · ${elapsed}`
    }
}
