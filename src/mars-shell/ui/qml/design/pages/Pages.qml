pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pages
    property string backLabel
    property string current: "main"
    default property alias pageItems: holder.data
    signal back()

    implicitWidth: holder.childrenRect.width
    implicitHeight: extentOf(currentPage)

    readonly property Page currentPage: find(current)
    readonly property Page leavingPage: _from !== "" ? find(_from) : null
    function find(name: string): Page {
        for (let i = 0; i < holder.children.length; ++i) {
            const page = holder.children[i] as Page
            if (page && page.name === name)
                return page
        }
        return null
    }
    function extentOf(page: Page): real {
        return page ? page.implicitHeight + (page.title !== "" ? Tokens.navHeight : 0) : 0
    }
    function shownShare(x: real): real {
        return Tokens.unit(1 - Math.abs(x) / Tokens.pageShift)
    }

    property string _from: ""
    property real _slide: 1
    property int _dir: 1
    property real _inFrom: 0
    property real _outFrom: 0

    function _onScreen(name: string): bool {
        return name === current || name === _from
    }

    function stepBack(): bool {
        if (current === "main")
            return false
        back()
        return true
    }
    function go(name: string, forward: var): void {
        if (name === current)
            return
        const incoming = find(name)
        const outgoing = currentPage
        _dir = (forward === undefined ? name !== "main" : forward) ? 1 : -1
        _inFrom = incoming && _onScreen(name) ? incoming.x : _dir * Tokens.pageShift
        _outFrom = outgoing ? outgoing.x : 0
        _from = current
        current = name
        if (Tokens.reducedMotion) {
            jump(name)
            return
        }
        slide.restart()
    }
    function jump(name: string): void {
        slide.stop()
        _from = ""
        _slide = 1
        current = name
    }

    NumberAnimation {
        id: slide
        target: pages
        property: "_slide"
        from: 0
        to: 1
        duration: Tokens.slideMs
        easing.type: Easing.OutCubic
        onFinished: pages._from = ""
    }

    Item {
        id: holder
        width: pages.width
        height: Math.max(pages.height, pages.extentOf(pages.leavingPage))
        clip: pages._from !== ""
    }

    Instantiator {
        model: holder.children.length
        delegate: QtObject {
            id: entry
            required property int index
            readonly property Page page: holder.children[index] as Page
            property Binding shown: Binding {
                target: entry.page; property: "visible"
                value: entry.page.name === pages.current || entry.page.name === pages._from
            }
            property Binding placed: Binding {
                target: entry.page; property: "x"
                value: entry.page.name === pages.current ? pages._inFrom * (1 - pages._slide)
                     : entry.page.name === pages._from ? pages._outFrom + (-pages._dir * Tokens.pageShift - pages._outFrom) * pages._slide : 0
            }
            property Binding faded: Binding { target: entry.page; property: "opacity"; value: pages.shownShare(entry.page.x) }
            property Binding sized: Binding { target: entry.page; property: "width"; value: pages.width }
            property Binding owner: Binding { target: entry.page; property: "pages"; value: pages }
        }
    }
}
