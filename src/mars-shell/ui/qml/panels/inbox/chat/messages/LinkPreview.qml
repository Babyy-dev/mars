pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: preview

    required property ChatView chatView
    required property string typed
    property bool wanted: true
    property string url
    property var shown: null
    property var off: []

    function firstLink(text: string): string {
        const found = text.match(/(?<![\w@])(?:https?:\/\/|www\.)\S+/i)
        const link = found ? found[0].replace(/[.,!?:;)\]}'">]+$/, "") : ""
        return link.length > "https://".length && link.includes(".") ? link : ""
    }
    function look(): void {
        const link = wanted ? firstLink(typed) : ""
        if (link === "" || off.includes(link)) {
            drop()
            return
        }
        if (link === url)
            return
        url = link
        Core.call("inbox.call_method", { service: chatView.service, method: "LinkPreview", args: [link] }, (ok, answer) => {
            if (link !== preview.url)
                return
            const got = ok ? answer.result : null
            preview.shown = got && got.title ? got : null
        })
    }
    function drop(): void {
        url = ""
        shown = null
    }
    function turnOff(): void {
        off = off.concat([url])
        drop()
    }
    function wantedWithSend(): bool {
        const link = firstLink(typed)
        return link === "" || !off.includes(link)
    }

    onTypedChanged: settle.restart()
    onWantedChanged: settle.restart()
    Timer { id: settle; interval: Tokens.previewSettleMs; onTriggered: preview.look() }
}
