pragma ComponentBehavior: Bound
import QtQuick

SettingsGroup {
    id: section

    required property var scheme
    required property list<string> recolourCollections
    required property list<string> colours
    required property real strength
    required property bool ownAccent
    required property var wallpaper
    required property string pending
    required property real viewTop
    required property real viewBottom
    signal chosen(var picture, real strength)

    readonly property list<string> schemeCollections: scheme ? (scheme.wallpapers ?? []) : []
    readonly property string schemeId: scheme ? scheme.id : ""
    property var favouriteOverrides: ({})
    readonly property var savedFavouriteRows: (wallpaper.favourites ?? {})[schemeId] ?? []
    readonly property list<string> savedFavourites: savedFavouriteRows.map(favourite => favourite.url)
    readonly property list<string> favourites: favouriteOverrides[schemeId] ?? savedFavourites
    property string pickedTab
    readonly property string tab: (pickedTab === "fav" && favourites.length) || pickedTab === "mine" || pickedTab === "any" || (pickedTab === "made" && schemeCollections.length) ? pickedTab
        : favourites.length ? "fav" : schemeCollections.length ? "made" : "any"
    readonly property list<string> collections: tab === "made" ? schemeCollections : tab === "any" ? recolourCollections : []
    readonly property var tabs: (favourites.length ? [{ key: "fav", name: "Favourites" }] : [])
        .concat(schemeCollections.length ? [{ key: "made", name: scheme ? `Made for ${scheme.name}` : "Made for" }] : [])
        .concat([{ key: "any", name: "Recoloured" }, { key: "mine", name: "Yours" }])
    property var catalogs: ({})
    property var failed: ({})
    property var asked: ({})
    property var thumbs: ({})
    property var thumbAsked: ({})
    property var thumbRemade: ({})
    property int shownCount: Tokens.wallpaperPage
    property string editing
    readonly property bool coreConnected: Core.connected
    readonly property bool loading: collections.some(repo => catalogs[repo] === undefined && failed[repo] === undefined)
    readonly property var pictures: tab === "fav" ? favourites.map(url => savedFavouriteRows.find(row => row.url === url) ?? pictureAt(url))
        : collections.reduce((all, repo) => all.concat(catalogs[repo] ?? []), [])
    readonly property string fetchError: collections.map(repo => failed[repo] ?? "").filter(error => error !== "")[0] ?? ""

    function fetch(): void {
        for (const repo of collections) {
            if (asked[repo])
                continue
            asked[repo] = true
            Core.call("wallpaper.catalog", { repo: repo }, (ok, reply) => {
                if (ok)
                    section.catalogs = Object.assign({}, section.catalogs, { [repo]: reply.pictures ?? [] })
                else if (reply.code === "disconnected")
                    delete section.asked[repo]
                else
                    section.failed = Object.assign({}, section.failed, { [repo]: reply.msg ?? reply.code ?? "" })
            })
        }
    }
    function thumbFor(url: string): void {
        if (thumbAsked[url])
            return
        thumbAsked[url] = true
        Core.call("wallpaper.thumb", { url: url }, (ok, reply) => {
            if (!ok || !reply.path) {
                delete section.thumbAsked[url]
                return
            }
            section.thumbs[url] = reply.path
            grid.showThumb(url, reply.path)
        })
    }
    function thumbGone(url: string): void {
        if (thumbRemade[url])
            return
        thumbRemade[url] = true
        delete thumbs[url]
        delete thumbAsked[url]
        grid.showThumb(url, "")
        thumbFor(url)
    }
    function nearEnd(): void {
        if (tab !== "mine" && shownCount < pictures.length)
            shownCount += Tokens.wallpaperPage
    }
    function pictureAt(url: string): var {
        return { url: url, name: decodeURIComponent(url.split("/").pop()).replace(/\.[^.]+$/, "").replace(/[-_]/g, " ") }
    }
    function recolours(picture: var): bool {
        const origin = originOf(picture)
        return !schemeCollections.some(collection => origin.startsWith(`${collection}/`)) || (wallpaper.follow !== false && !ownAccent)
    }
    function choose(picture: var): void {
        chosen({ target: { url: picture.url }, recolour: recolours(picture) }, strength)
    }
    function favour(picture: var, on: bool): void {
        const scheme = schemeId
        const list = favourites.filter(url => url !== picture.url).concat(on ? [picture.url] : [])
        favouriteOverrides = Object.assign({}, favouriteOverrides, { [scheme]: list })
        Core.call("wallpaper.favourite", { scheme: scheme, url: picture.url, on: on },
                  () => section.favouriteOverrides = Object.assign({}, section.favouriteOverrides, { [scheme]: undefined }))
    }
    function originOf(picture: var): string {
        const [repoUrl, path] = picture.url.split("/HEAD/")
        return `${repoUrl.split("/").slice(-2).join("/")}/${decodeURIComponent(path ?? "")}`
    }

    onSchemeChanged: if (pickedTab !== "mine") pickedTab = ""
    onTabChanged: shownCount = Tokens.wallpaperPage
    onCollectionsChanged: {
        shownCount = Tokens.wallpaperPage
        fetch()
    }
    Component.onCompleted: fetch()
    onCoreConnectedChanged: {
        if (!coreConnected)
            return
        fetch()
        grid.seeAgain()
    }

    Item {
        id: tabsRow
        width: section.width
        height: choice.height + Tokens.settingsCardPad
        Segmented {
            id: choice
            x: Tokens.settingsCardPad
            y: Tokens.settingsCardPad
            width: Math.min(implicitWidth, tabsRow.width - 2 * Tokens.settingsCardPad)
            choices: section.tabs
            chosen: section.tab
            onPicked: key => {
                section.pickedTab = key
                section.editing = ""
            }
        }
    }

    WallpaperGrid {
        id: grid
        x: Tokens.settingsCardPad
        width: section.width - 2 * Tokens.settingsCardPad
        visible: section.tab !== "mine" && section.pictures.length > 0
        pictures: section.pictures
        shownCount: section.shownCount
        thumbs: section.thumbs
        colours: section.colours
        recolours: section.recolours
        favourites: section.favourites
        strength: section.strength
        current: section.wallpaper.origin ?? ""
        pending: section.pending
        viewTop: section.viewTop - y
        viewBottom: section.viewBottom - y
        originOf: section.originOf
        onSeen: url => section.thumbFor(url)
        onLost: url => section.thumbGone(url)
        onLoaded: url => delete section.thumbRemade[url]
        onPicked: picture => section.choose(picture)
        onFavourited: (picture, on) => section.favour(picture, on)
    }

    Column {
        width: section.width
        visible: section.tab !== "mine" && section.tab !== "fav" && section.pictures.length === 0
        topPadding: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        spacing: Tokens.fieldGap
        Spinner {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: waiting.shown
            spinning: visible
            Pending { id: waiting; active: section.loading }
        }
        Txt {
            width: parent.width
            visible: !section.loading
            horizontalAlignment: Text.AlignHCenter
            role: section.fetchError !== "" ? "danger" : "strong"
            wrapMode: Text.Wrap
            text: section.fetchError !== "" ? section.fetchError
                : section.tab === "made" && section.scheme ? `Nothing made for ${section.scheme.name} yet` : "No pictures"
        }
        Button {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: !section.loading && section.tab === "made" && section.fetchError === ""
            kind: "primary"
            text: "Show recoloured"
            onClicked: section.pickedTab = "any"
        }
    }

    YoursBody {
        width: section.width
        visible: section.tab === "mine"
        wallpaper: section.wallpaper
        colours: section.colours
        strength: section.strength
        schemeName: section.scheme ? section.scheme.name : ""
        editing: section.editing
        onOpened: path => section.editing = path
        onCancelled: section.editing = ""
        onUsed: (path, strength) => {
            section.editing = ""
            section.chosen({ target: { path: path }, recolour: true }, strength)
        }
    }
}
