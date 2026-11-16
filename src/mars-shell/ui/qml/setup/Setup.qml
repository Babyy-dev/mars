pragma ComponentBehavior: Bound
import QtQuick

Sheet {
    id: setup
    name: "setup"

    readonly property var run: progress.data
    readonly property bool ended: hasEnded(run.state)

    function hasEnded(state: string): bool {
        return state === "done" || state === "problems"
    }

    function syncLoader(): void {
        const state = progress.data.state ?? ""
        if (hasEnded(state))
            loader.finish(state === "done")
        else if (loader.finished)
            loader.reset()
    }

    function dismiss(): void {
        if (run.sheet)
            Core.call("setup.dismiss", {}, Core.logged("setup: dismiss"))
    }

    Topic {
        id: progress
        name: "setup"
        onChanged: setup.syncLoader()
    }

    onOpening: {
        loader.reset()
        syncLoader()
    }
    onGone: dismiss()
    onKeyPressed: event => {
        const k = event.key
        if (ended && (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space)) {
            close()
            event.accepted = true
        }
    }

    Glass {
        inset: Tokens.statusInset

        Column {
            width: Tokens.statusWidth
            spacing: Tokens.statusGap

            DotsLoader {
                id: loader
                anchors.horizontalCenter: parent.horizontalCenter
                color: finished ? Theme.green : Theme.fg
                failedColor: Theme.yellow
            }
            Txt {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                role: "headline"
                text: setup.run.title ?? ""
            }
            Txt {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                role: "meta"
                text: setup.run.text ?? ""
                visible: text !== ""
            }
            Txt {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                role: "caption"
                num: true
                text: setup.run.clock ?? ""
                visible: text !== ""
            }
        }
    }
}
