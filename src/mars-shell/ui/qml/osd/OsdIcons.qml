pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    readonly property var slashed: ({ "camera-disabled-symbolic": "camera-photo-symbolic",
                                      "touchpad-disabled-symbolic": "input-touchpad-symbolic",
                                      "microphone-disabled-symbolic": "audio-input-microphone-symbolic" })
    readonly property var alias: ({ "camera-web-symbolic": "camera-photo-symbolic" })
    readonly property var padlock: ({ "changes-prevent-symbolic": false, "changes-allow-symbolic": true })
    readonly property var slashTargets: Object.values(slashed)

    function baseOf(s: var): var {
        if (s.kind !== "message")
            return [s.icon, false]
        if (s.icon in padlock)
            return ["padlock", padlock[s.icon]]
        return [slashed[s.icon] ?? alias[s.icon] ?? s.icon, s.icon in slashed]
    }
}
