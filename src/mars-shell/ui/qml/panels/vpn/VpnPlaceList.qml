pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: places
    required property Vpn panel
    required property var rows
    property string chosen
    property string working
    property bool connects: true
    property string tag: "vpn"
    property string emptyText
    default property alias head: headSlot.data
    signal picked(key: string)
    signal aboutAsked(page: string)

    property string query: ""
    property var opened: ({})
    readonly property var shownRows: connects ? rows : rows.filter(r => !r.offer)
    readonly property int placeCount: shownRows.filter(r => r.kind !== "city").length
    readonly property int providers: new Set(shownRows.map(r => r.provider)).size
    readonly property var placeGroups: groupPlaces(shownRows, query.trim().toLowerCase(), opened)
    readonly property bool headed: headSlot.visibleChildren.length > 0

    function reset(): void {
        query = ""
        search.clear()
        opened = ({})
    }
    function clearQuery(): bool {
        if (query === "")
            return false
        query = ""
        search.clear()
        return true
    }
    function toggleCities(key: string): void {
        const next = Object.assign({}, opened)
        if (next[key])
            delete next[key]
        else
            next[key] = true
        opened = next
    }
    function countryEntries(country: var, cities: var, q: string, expandedByHand: bool): var {
        const matched = cities.filter(x => x.search.indexOf(q) >= 0)
        const hit = country.search.indexOf(q) >= 0
        if (q && !hit && !matched.length)
            return []
        const many = country.cities > 1
        const expanded = many && (expandedByHand || (q !== "" && matched.length > 0 && !hit))
        const entries = [{ row: country, many: many, expanded: expanded }]
        if (expanded)
            for (const city of (hit || !q ? cities : matched))
                entries.push({ row: city, many: false, expanded: false })
        return entries
    }
    function groupPlaces(all: var, q: string, byHand: var): var {
        const providerNames = [...new Set(all.map(r => r.provider))]
        const out = []
        for (const provider of providerNames) {
            const rows = all.filter(r => r.provider === provider)
            const found = []
            for (const r of rows) {
                if (r.kind === "country")
                    found.push(...countryEntries(r, rows.filter(x => x.kind === "city" && x.parent === r.id), q, !!byHand[r.id]))
                else if (r.kind === "server" && (!q || r.search.indexOf(q) >= 0))
                    found.push({ row: r, many: false, expanded: false })
            }
            if (found.length)
                out.push({ provider: provider, rows: found })
        }
        return out
    }

    Field {
        id: search
        objectName: places.tag + ".search"
        visible: places.placeCount >= Tokens.placesSearchFrom
        width: parent.width
        kind: "search"
        placeholder: "Search"
        onEdited: text => places.query = text
        onCleared: places.query = ""
    }
    Gap { wide: false; visible: search.visible }
    ScrollBox {
        id: scroller
        width: parent.width
        height: Math.max(Tokens.subPageMinHeight, places.panel.mainHeight - Tokens.navHeight - (search.visible ? search.height + Tokens.pad : 0))
        maxHeight: height
        Column {
            id: headSlot
            width: scroller.width
        }
        Repeater {
            model: places.placeGroups
            Column {
                id: pg
                required property var modelData
                required property int index
                width: scroller.width
                Header {
                    visible: places.providers > 1
                    first: pg.index === 0 && !places.headed
                    text: pg.modelData.provider
                }
                Gap { visible: places.providers <= 1 && (pg.index > 0 || places.headed) }
                Group {
                    width: parent.width
                    Repeater {
                        model: pg.modelData.rows
                        SettingsRow {
                            id: place
                            required property var modelData
                            readonly property var r: modelData.row
                            objectName: places.tag + ".place." + r.id
                            indent: true
                            size: r.kind === "city" ? "short" : ""
                            title: r.title
                            lead: r.kind === "city" ? " " : r.glyph
                            leadClass: r.kind === "country" ? "flag" : ""
                            value: r.value
                            check: r.id === places.chosen
                            readonly property bool explained: places.connects && r.about !== ""
                            pending: r.id === places.working
                            clickable: true
                            onClicked: places.picked(r.id)
                            extra: Component {
                                RowButton {
                                    shown: place.explained || place.modelData.many
                                    glyph: place.explained ? Tokens.glyphInfo : Tokens.glyphNext
                                    tip: place.explained ? `About ${place.r.title}` : "Cities"
                                    turned: !place.explained && place.modelData.expanded
                                    onClicked: place.explained ? places.aboutAsked(place.r.about) : places.toggleCities(place.r.id)
                                }
                            }
                        }
                    }
                }
            }
        }
        EmptyState {
            visible: places.placeGroups.length === 0 && text !== ""
            text: places.query !== "" ? "No matches" : places.headed ? "" : places.emptyText
        }
    }
}
