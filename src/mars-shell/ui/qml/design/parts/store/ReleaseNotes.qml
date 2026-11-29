pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: notes

    required property var releases

    function dayOf(text: string): string {
        return Format.shortDate(Date.fromLocaleDateString(Qt.locale(), text, "yyyy-MM-dd"), "d MMM yyyy")
    }

    visible: releases.length > 0

    Header {
        first: true
        inset: 0
        below: Tokens.storeHeadingBelow
        role: "headline"
        text: "What's new"
    }

    Column {
        width: notes.width
        spacing: Tokens.gap

        Repeater {
            model: notes.releases

            Column {
                id: release
                required property var modelData
                width: notes.width
                spacing: Tokens.controlGap

                Row {
                    spacing: Tokens.gap
                    Txt { id: version; role: "strong"; text: `Version ${release.modelData.version}` }
                    Txt {
                        anchors.baseline: version.baseline
                        visible: (release.modelData.date ?? "") !== ""
                        role: "caption"
                        text: visible ? notes.dayOf(release.modelData.date) : ""
                    }
                }
                Txt {
                    width: parent.width
                    visible: text !== ""
                    role: "body"
                    wrapMode: Text.Wrap
                    text: release.modelData.text ?? ""
                }
            }
        }
    }
}
