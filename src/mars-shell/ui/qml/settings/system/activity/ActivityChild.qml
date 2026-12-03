pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: child

    required property ActivityView page
    required property var sample
    required property bool parentOff
    readonly property var kindWords: ({ window: "Window", process: "Process", unit: "Service" })

    nested: true
    title: sample.name ?? ""
    sub: kindWords[sample.kind] ?? ""
    faded: sample.state === "off"
    fadeTrail: false
    trail: Component {
        ColumnCells {
            values: child.page.childCellsOf(child.sample)
            chevronRoom: true
            busy: (child.sample.pending ?? "") !== ""
            end: child.sample.switchable ? accountSwitch : child.sample.kind === "window" ? closeButton : null
        }
    }
    Component {
        id: accountSwitch
        Switch {
            enabled: !child.parentOff
            checked: child.sample.state !== "off"
            act: (on, done) => child.page.setFeature(child.sample.id, on, false, done)
        }
    }
    Component {
        id: closeButton
        GlyphButton {
            glyph: Tokens.glyphClose
            tip: "Close window"
            onClicked: child.page.run("activity.close_window", { address: child.sample.address }, null)
        }
    }
}
