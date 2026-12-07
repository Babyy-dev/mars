pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: sample

    required property Item behind
    required property string shape
    property var look: null
    property bool solid: false

    readonly property real ground: sample.solid || !sample.look ? 1 : sample.look.ground / 100
    readonly property real barShare: 0.15
    readonly property real insetShare: 0.08
    readonly property real insetAcross: sample.insetShare * sample.height / Math.max(1, sample.width)
    readonly property real floatingCorner: 2
    readonly property list<real> islandWidths: [0.3, 0.22, 0.26]
    readonly property list<rect> islands: [
        Qt.rect(sample.insetAcross, sample.insetShare, sample.islandWidths[0], sample.barShare),
        Qt.rect(0.5 - sample.islandWidths[1] / 2, sample.insetShare, sample.islandWidths[1], sample.barShare),
        Qt.rect(1 - sample.insetAcross - sample.islandWidths[2], sample.insetShare, sample.islandWidths[2], sample.barShare)
    ]
    readonly property list<rect> faces: sample.shape === "islands" ? sample.islands
        : sample.shape === "floating" ? [Qt.rect(sample.insetAcross, sample.insetShare, 1 - 2 * sample.insetAcross, sample.barShare)]
        : [Qt.rect(0, 0, 1, sample.barShare)]
    readonly property real faceCorner: sample.shape === "islands" ? Math.round(sample.height * sample.barShare) / 2
        : sample.shape === "floating" ? sample.floatingCorner
        : 0

    Repeater {
        model: sample.faces
        GlassPane {
            id: face
            required property rect modelData
            behind: sample.behind
            area: face.modelData
            corner: sample.faceCorner
            look: sample.look
            ground: sample.ground
        }
    }
}
