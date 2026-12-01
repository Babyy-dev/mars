pragma ComponentBehavior: Bound
import QtQuick

ListRow {
    id: placeRow

    required property FileBrowser browser
    required property string name
    required property string glyph
    property string path: ""
    property bool opens: true
    property string into: opens ? path : ""
    property bool here: opens && path === browser.folder && !browser.searching && !browser.elsewhere
    property var choices: []
    property bool busy: false
    property alias trail: label.trailing
    readonly property var arrivals: path === "" ? [] : browser.arrivals.filter(each => each.place === path)
    readonly property real arriving: arrivals.length === 0 ? -1
        : arrivals.reduce((sum, each) => sum + (each.fraction ?? 0), 0) / arrivals.length

    function offerChoices(x: real, y: real): void {
        browser.menu.popup(placeRow, x, y, choices, "")
    }

    padX: Tokens.relatedGap
    Accessible.name: name
    selected: carry.hot || here
    onMenuAsked: if (choices.length > 0) offerChoices(width / 2, height)

    NewWindowTap {
        browser: placeRow.browser
        folder: placeRow.opens ? placeRow.path : ""
    }
    SideLabel {
        id: label
        glyph: Tokens.placeGlyph(placeRow.glyph)
        text: placeRow.name
        strong: placeRow.selected
        RingButton {
            id: ring
            visible: placeRow.arriving >= 0
            progress: placeRow.arriving
            onClicked: placeRow.browser.progressAsked(ring, "", placeRow.path)
        }
        Spinner {
            width: Tokens.iconSize
            height: Tokens.iconSize
            visible: spinning
            spinning: placeRow.busy
        }
    }
    FileCarry {
        id: carry
        parent: placeRow
        anchors.fill: parent
        browser: placeRow.browser
        into: placeRow.into
    }
    SecondaryTap {
        enabled: placeRow.choices.length > 0
        onAsked: (x, y) => placeRow.offerChoices(x, y)
    }
}
