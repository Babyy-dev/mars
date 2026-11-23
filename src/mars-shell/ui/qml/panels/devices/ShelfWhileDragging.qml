pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: slot

    property bool held: false
    readonly property bool linked: bar.value !== null && bar.value !== undefined
    readonly property bool panelOpen: Shell.shown.includes("devices")
    readonly property bool wanted: drag.data.active === true && drag.data.sendable === true && linked && !panelOpen

    property list<QtObject> parts: [
        Topic { id: drag; name: "drag" },
        Topic { id: bar; name: "link.bar" },
        Instantiator {
            model: slot.wanted || slot.held ? 1 : 0
            onObjectAdded: slot.held = true
            delegate: Shelf {
                dragging: slot.wanted
                pointerX: drag.data.x ?? NaN
                pointerY: drag.data.y ?? NaN
                onFinished: slot.held = false
            }
        }
    ]
}
