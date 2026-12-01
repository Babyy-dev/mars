pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    property string lead
    property string abridged
    property string other
    property string full
    property string error
    property bool live: false
    readonly property int gap: 10
    readonly property int roomHeight: 54
    readonly property bool failed: error !== ""
    readonly property real smallestShare: Tokens.headline / Tokens.figure
    readonly property bool leadFits: (Math.ceil(wholeMetrics.advanceWidth) + 1) * smallestShare <= width
    readonly property int digitRoom: Math.floor(width / (digitMetrics.advanceWidth * smallestShare))
    readonly property string shownLead: leadFits || abridged === "" ? lead : abridged
    readonly property bool cut: shownLead !== lead
    readonly property real leadNatural: Math.ceil(leadMetrics.advanceWidth) + 1
    readonly property real leadFloor: leadNatural * Tokens.display / Tokens.figure
    readonly property bool otherFits: other !== "" && !cut && width - otherText.implicitWidth - gap >= leadFloor
    readonly property real leadRoom: otherFits ? width - otherText.implicitWidth - gap : width
    readonly property bool shrunk: cut || leadNatural > leadRoom || (other !== "" && !otherFits)
    signal swapAsked()

    implicitHeight: roomHeight

    function settle(): void { settler.play() }

    TextMetrics {
        id: leadMetrics
        font: leadText.font
        text: line.shownLead
    }

    TextMetrics {
        id: wholeMetrics
        font: leadText.font
        text: line.lead
    }

    TextMetrics {
        id: digitMetrics
        font: leadText.font
        text: "0"
    }

    Settle {
        id: settler
        width: line.width
        height: line.height

        Txt {
            id: leadText
            visible: !line.failed
            x: line.width - width
            width: Math.min(line.leadNatural, line.leadRoom)
            height: line.height
            role: "figure"
            num: true
            horizontalAlignment: Text.AlignRight
            fontSizeMode: Text.Fit
            minimumPixelSize: Tokens.headline
            wrapMode: Text.WrapAnywhere
            maximumLineCount: 2
            text: line.shownLead
            color: line.live ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fgBright
        }

        Txt {
            id: otherText
            visible: line.otherFits && !line.failed
            x: leadText.x - line.gap - width
            anchors.baseline: leadText.baseline
            role: "sub"
            size: Tokens.headline
            num: true
            text: line.other
        }

        Txt {
            visible: line.failed
            width: line.width
            height: line.height
            horizontalAlignment: Text.AlignRight
            wrapMode: Text.Wrap
            maximumLineCount: 2
            role: "danger"
            size: Tokens.headline
            text: line.error
        }
    }

    TipHover { text: line.shrunk && !line.failed ? line.full : "" }
    TapHandler {
        enabled: line.other !== "" && !line.failed
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: line.swapAsked()
    }
}
