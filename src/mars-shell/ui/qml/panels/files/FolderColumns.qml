pragma ComponentBehavior: Bound
import QtQuick

FolderView {
    id: columns

    readonly property var crumbs: browser.placeState.crumbs ?? []
    readonly property bool previewing: browser.chosen.length > 0
    property var held: ({ column: "", folder: "" })
    property var ownWidths: ({})
    property real shownWidth: 0
    property string clickedInto: ""
    property var menuOnArrival: null
    readonly property int focusedColumn: {
        const at = held.folder === browser.folder ? crumbs.findIndex(crumb => crumb.path === held.column) : -1
        return at >= 0 ? at : crumbs.length - 1
    }

    function reveal(index: int): void { columnAt(lanes.count - 1)?.reveal(index) }
    function itemAt(index: int): Item { return columnAt(lanes.count - 1)?.itemAt(index) ?? null }
    function columnAt(at: int): FolderColumn { return lanes.itemAt(at) as FolderColumn }
    function widthOf(path: string): real { return ownWidths[path] ?? browser.columnWidth }
    readonly property real lanesWidth: {
        let sum = 0
        for (let at = 0; at < lanePaths.count; ++at)
            sum += widthOf(lanePaths.get(at).path)
        return sum
    }

    function resize(path: string, wanted: real, all: bool): void {
        const width = fit.clamped(wanted)
        if (all) {
            browser.columnWidth = width
            ownWidths = ({})
        } else {
            ownWidths = Object.assign({}, ownWidths, { [path]: width })
        }
    }

    function click(path: string, row: var): void {
        pick(path, row)
        clickedInto = browser.folder
    }

    function pick(path: string, row: var): void {
        if (browser.opensAsFolder(row)) {
            held = { column: path, folder: row.path }
            browser.goTo(row.path)
            return
        }
        chooseIn(path, row)
    }

    function chooseIn(path: string, row: var): void {
        held = { column: "", folder: "" }
        browser.goTo(path)
        browser.chooseFile(row)
    }

    function menuFor(path: string, row: var, at: Item, x: real, y: real): void {
        chooseIn(path, row)
        menuOnArrival = { folder: path, row: row, at: at, x: x, y: y }
        showArrivedMenu()
    }

    function showArrivedMenu(): void {
        if (menuOnArrival && browser.placeState.writable !== undefined)
            Qt.callLater(popArrivedMenu)
    }

    function popArrivedMenu(): void {
        const asked = menuOnArrival
        menuOnArrival = null
        const stillChosen = asked && browser.folder === asked.folder && browser.chosen.length === 1 && browser.chosen[0] === asked.row.path
        if (!stillChosen || !asked.at)
            return
        sync()
        lanesRow.forceLayout()
        settle(false)
        browser.menu.popup(asked.at, asked.x, asked.y, browser.fileMenu.choicesFor(asked.row), "")
    }

    function indexIn(rows: RowModel, path: string): int {
        const at = rows.indexOf(path.slice(path.lastIndexOf("/") + 1))
        return at >= 0 && rows.get(at).path === path ? at : -1
    }

    function stepIn(at: int, by: int): void {
        const lane = columnAt(at)
        const rows = lane?.rows
        if (!rows || rows.count === 0)
            return
        const last = at === crumbs.length - 1
        const now = last ? browser.cursor : indexIn(rows, crumbs[at + 1].path)
        const next = Math.max(0, Math.min(rows.count - 1, now < 0 ? 0 : now + by))
        const row = rows.get(next)
        if (row.id === "" || (row.path === (last ? "" : crumbs[at + 1].path)))
            return
        pick(crumbs[at].path, row)
        lane.reveal(next)
    }

    function key(event: KeyEvent): bool {
        clickedInto = ""
        if (event.modifiers & (Qt.ControlModifier | Qt.ShiftModifier | Qt.AltModifier))
            return false
        const at = focusedColumn
        const last = crumbs.length - 1
        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
            stepIn(at, event.key === Qt.Key_Up ? -1 : 1)
            return true
        }
        if (event.key === Qt.Key_Right) {
            if (at < last) {
                held = { column: "", folder: "" }
                const rows = columnAt(last)?.rows
                if (rows && rows.count > 0 && rows.get(0).id !== "")
                    pick(crumbs[last].path, rows.get(0))
            }
            return true
        }
        if (event.key === Qt.Key_Left) {
            if (at > 0) {
                held = { column: crumbs[at - 1].path, folder: crumbs[at].path }
                if (at === last)
                    browser.chosen = []
                else
                    browser.goTo(crumbs[at].path)
            }
            return true
        }
        return (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && at < last
    }

    function sync(): void {
        if (crumbs.length === 0)
            return
        let same = 0
        while (same < lanePaths.count && same < crumbs.length && lanePaths.get(same).path === crumbs[same].path)
            ++same
        if (same < lanePaths.count)
            lanePaths.remove(same, lanePaths.count - same)
        for (let at = same; at < crumbs.length; ++at)
            lanePaths.append({ path: crumbs[at].path })
    }

    function settle(toEnd: bool): void {
        const room = strip.width
        const end = lanesRow.width
        const grew = toEnd || end > shownWidth
        shownWidth = end
        let to = grew ? end - room : Math.min(slide.target, end - room)
        const focused = columnAt(focusedColumn)
        if (!grew && focused && focused.x < to)
            to = focused.x
        else if (!grew && focused && focused.x + focused.width > to + room)
            to = focused.x + focused.width - room
        if (clickedInto !== "" && clickedInto === browser.folder)
            slide.target = Math.max(0, to)
        else
            slide.jump(Math.max(0, to))
    }

    onCrumbsChanged: sync()
    Connections {
        target: columns.browser
        function onFolderChanged(): void {
            if (columns.browser.folder !== columns.clickedInto)
                columns.clickedInto = ""
        }
        function onPlaceStateChanged(): void {
            columns.showArrivedMenu()
        }
    }
    onFocusedColumnChanged: Qt.callLater(settle, false)
    Component.onCompleted: {
        sync()
        settle(true)
    }

    ListModel { id: lanePaths }
    Spring {
        id: slide
        feel: Feels.glide
        onValueChanged: if (!strip.moving) strip.contentX = value
    }
    ColumnFit {
        id: fit
        least: columns.browser.zoomed(Tokens.pickerColumnLeast)
        most: Tokens.pickerColumnMost
        rowRoom: columns.browser.zoomed(Tokens.pickerColumnRowRoom)
        font: nameFont.font
    }
    Txt { id: nameFont; visible: false }

    Flickable {
        id: strip
        width: columns.width
        height: columns.height
        contentWidth: lanesRow.width
        contentHeight: height
        flickableDirection: Flickable.HorizontalFlick
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentWidth > width
        clip: true
        onWidthChanged: {
            columns.settle(true)
            slide.jump(slide.target)
        }
        onMovementEnded: slide.jump(contentX)

        Row {
            id: lanesRow
            height: strip.height
            onWidthChanged: Qt.callLater(columns.settle, false)

            Repeater {
                id: lanes
                model: lanePaths
                FolderColumn {
                    id: lane
                    required property int index
                    browser: columns.browser
                    next: lane.index + 1 < columns.crumbs.length ? columns.crumbs[lane.index + 1].path : ""
                    current: lane.index === columns.crumbs.length - 1
                    width: columns.widthOf(lane.path)
                    height: lanesRow.height
                    onPicked: row => columns.click(lane.path, row)
                    onMenuAsked: (row, at, x, y) => columns.menuFor(lane.path, row, at, x, y)
                    onResized: (wanted, all) => columns.resize(lane.path, wanted, all)
                    onFitAsked: columns.resize(lane.path, fit.fit(lane.rows), false)
                }
            }
            PreviewPane {
                width: Math.max(Tokens.pickerColumnsPreview, strip.width - columns.lanesWidth)
                height: lanesRow.height
                visible: columns.previewing
                browser: columns.browser
            }
        }
    }
}
