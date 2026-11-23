import QtQuick

Item {
    id: zoomKeys

    property bool active: true

    function step(by: int): void {
        const steps = by === 0 ? 0 : Math.round((TextZoom.factor - 1) / Tokens.textZoomStep) + by
        TextZoom.factor = 1 + Math.max(-Tokens.textZoomStepsDown, Math.min(Tokens.textZoomStepsUp, steps)) * Tokens.textZoomStep
    }

    Shortcut { enabled: zoomKeys.active; sequences: ["Ctrl+=", "Ctrl++"]; onActivated: zoomKeys.step(1) }
    Shortcut { enabled: zoomKeys.active; sequences: ["Ctrl+-", "Ctrl+_"]; onActivated: zoomKeys.step(-1) }
    Shortcut { enabled: zoomKeys.active; sequence: "Ctrl+0"; onActivated: zoomKeys.step(0) }
}
