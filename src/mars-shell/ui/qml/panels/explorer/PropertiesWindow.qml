pragma ComponentBehavior: Bound
import QtQuick

AppWindow {
    id: properties

    required property int key
    required property ExplorerApp app
    readonly property var asked: app.inspecting[key] ?? ({ paths: [], rows: [], window: "" })
    readonly property list<string> paths: asked.paths
    readonly property bool several: paths.length > 1
    property var details: []
    property var facts: ({})
    property string notice: ""
    readonly property var item: !several && details.length > 0 && !details[0].error ? details[0] : null
    readonly property int typeMask: 0o170000
    readonly property int whereDepth: 3
    readonly property bool folder: item !== null && (item.type_bits & typeMask) === 0o040000
    readonly property var size: sizeTopic.data
    readonly property var picture: asked.rows[0] ?? ({ path: paths[0] ?? "", kind: folder ? "folder" : "" })

    function leave(): void {
        close()
        Qt.callLater(app.propertiesClosed, key)
    }
    function refresh(): void {
        Core.call("props.details", { paths: paths }, (ok, reply) => {
            if (!ok) {
                properties.notice = reply.msg ?? reply.code ?? ""
                return
            }
            properties.details = reply.details
            const broken = reply.details.find(entry => entry.error)
            if (broken)
                properties.notice = broken.message
        })
    }
    function describe(): void {
        if (several)
            return
        Core.call("files.details", { path: paths[0] }, (ok, reply) => {
            if (ok)
                properties.facts = reply
        })
    }
    function items(count: int, one: string, many: string): string { return count === 1 ? `1 ${one}` : `${count} ${many}` }
    function sizeText(): string {
        if (size.bytes === undefined)
            return "Counting…"
        const counting = size.done ? "" : size.stalled ? " · waiting for the drive" : " · counting"
        return Format.bytes(size.bytes) + counting
    }
    function contents(): string {
        const walked = [items(size.files ?? 0, "file", "files"), items(size.folders ?? 0, "folder", "folders")]
        if (size.unreadable > 0)
            walked.push(`${size.unreadable} unreadable`)
        return walked.join(", ")
    }
    function kindText(): string {
        if (several) {
            const folders = asked.rows.filter(row => row.kind === "folder").length
            return asked.rows.length < paths.length ? items(paths.length, "item", "items")
                 : folders === paths.length ? items(folders, "folder", "folders")
                 : folders === 0 ? items(paths.length, "file", "files")
                 : `${items(paths.length - folders, "file", "files")}, ${items(folders, "folder", "folders")}`
        }
        return item?.link_target ? "Link" : folder ? "Folder" : facts.kind_text ?? ""
    }
    function where(): string {
        const parents = paths.map(path => path.slice(0, Math.max(1, path.lastIndexOf("/"))))
        if (!parents.every(parent => parent === parents[0]))
            return "Several folders"
        const names = parents[0].split("/").filter(name => name !== "")
        return names.length === 0 ? "/" : names.slice(-whereDepth).join(" › ")
    }
    function when(ms: var): string { return ms === null || ms === undefined ? "" : Format.dateTime(new Date(ms)) }
    function rows(): list<var> {
        const shown = [["Where", where()], ["Size", sizeText()]]
        if (several || folder)
            shown.push(["Contains", contents()])
        if (size.on_disk !== undefined)
            shown.push(["On disk", Format.bytes(size.on_disk)])
        if (facts.width)
            shown.push(["Dimensions", `${facts.width} × ${facts.height}`])
        if (item?.link_target)
            shown.push(["Points to", item.link_target])
        if (item)
            shown.push(["Modified", when(item.modified)], ["Created", when(item.created)], ["Opened", when(item.accessed)])
        return shown.filter(row => row[1] !== "")
    }

    name: `properties-${key}`
    title: several ? `${paths.length} items` : Format.baseName(paths[0] ?? "") || "/"
    implicitWidth: Tokens.propertiesWidth
    implicitHeight: several ? Tokens.propertiesSeveralHeight : Tokens.propertiesHeight
    minimumWidth: implicitWidth
    maximumWidth: implicitWidth
    minimumHeight: implicitHeight
    maximumHeight: implicitHeight
    shown: true
    onClosed: Qt.callLater(app.propertiesClosed, key)
    Component.onCompleted: {
        refresh()
        describe()
    }

    Topic {
        id: sizeTopic
        name: properties.paths.length > 0 ? `props.size/${Core.segment(properties.paths.join(String.fromCharCode(0)))}` : ""
    }
    Shortcut { sequence: "Escape"; onActivated: properties.leave() }

    WindowPage {
        id: page
        current: true
        below: Tokens.appSide - Tokens.appPageTop
        windowWidth: properties.width
        windowHeight: properties.height

        Item {
            width: page.width
            height: Math.max(face.height, words.implicitHeight) + Tokens.pad
            FilePicture {
                id: face
                size: Tokens.propertiesPicture
                large: true
                file: properties.picture
            }
            Column {
                id: words
                x: face.width + Tokens.inner
                width: parent.width - x
                anchors.verticalCenter: face.verticalCenter
                Txt {
                    width: parent.width
                    role: "title"
                    wrapMode: Text.WrapAnywhere
                    maximumLineCount: 2
                    elide: Text.ElideMiddle
                    text: properties.title
                }
                Txt {
                    width: parent.width
                    role: "sub"
                    elide: Text.ElideRight
                    text: properties.kindText()
                }
            }
        }
        Group {
            width: page.width
            Repeater {
                model: properties.rows()
                SettingsRow {
                    required property var modelData
                    title: modelData[0]
                    value: modelData[1]
                    valueNum: true
                }
            }
        }
        PropertiesAccess {
            id: accessPart
            width: page.width
            visible: properties.item !== null && !properties.item.link_target
            item: properties.item
            folder: properties.folder
            window: properties.asked.window
            onChanged: properties.refresh()
        }
        Footer {
            visible: properties.notice !== ""
            tone: "danger"
            text: properties.notice
        }
    }
}
