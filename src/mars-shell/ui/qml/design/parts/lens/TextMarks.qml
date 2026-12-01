pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: marks

    property var words: []
    property int first: -1
    property int last: -1
    property color color: Theme.accentAlt
    property real strength: 1
    readonly property real fillAlpha: 0.45
    readonly property int pad: 3
    readonly property real corner: Tokens.small
    readonly property int handle: 7
    readonly property bool picked: first >= 0 && last >= first && last < words.length

    function spans(): var {
        const out = []
        for (let i = first; picked && i <= last; ++i) {
            const w = words[i]
            const span = i > first && w.joins ? out[out.length - 1] : null
            if (!span) {
                out.push({ left: w.x, top: w.y, right: w.x + w.w, bottom: w.y + w.h })
                continue
            }
            span.top = Math.min(span.top, w.y)
            span.right = Math.max(span.right, w.x + w.w)
            span.bottom = Math.max(span.bottom, w.y + w.h)
        }
        return out
    }

    Repeater {
        model: marks.spans()
        RoundedBox {
            required property var modelData
            x: modelData.left - marks.pad
            y: modelData.top - marks.pad
            width: modelData.right - modelData.left + 2 * marks.pad
            height: modelData.bottom - modelData.top + 2 * marks.pad
            radius: marks.corner
            color: Theme.alpha(marks.color, marks.fillAlpha * marks.strength)
        }
    }

    RoundedBox {
        readonly property var word: marks.picked ? marks.words[marks.first] : null
        visible: word !== null
        x: word ? word.x - 2 * marks.handle : 0
        y: word ? word.y + word.h : 0
        width: 2 * marks.handle
        height: width
        radius: marks.handle
        topRightRadius: 0
        color: Theme.alpha(marks.color, marks.strength)
    }

    RoundedBox {
        readonly property var word: marks.picked ? marks.words[marks.last] : null
        visible: word !== null
        x: word ? word.x + word.w : 0
        y: word ? word.y + word.h : 0
        width: 2 * marks.handle
        height: width
        radius: marks.handle
        topLeftRadius: 0
        color: Theme.alpha(marks.color, marks.strength)
    }
}
