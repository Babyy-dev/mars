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
    readonly property bool folder: item?.kind === "folder"
    readonly property var size: sizeTopic.data
    readonly property var picture: asked.rows[0] ?? ({ path: paths[0] ?? "", kind: folder ? "folder" : "" })
    readonly property bool trashed: paths.length > 0 && asked.rows.length === paths.length && asked.rows.every(row => (row.trash ?? "") !== "")

    function leave(): void {
        close()
        app.propertiesClosed(key)
    }
    function refresh(): void {
        Core.call("props.details", { paths: paths }, (ok, reply) => {
            if (!ok) {
                properties.notice = Format.failure(reply)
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
    function sizeText(): string {
        if (size.bytes === undefined)
            return "Counting…"
        const counting = size.done ? "" : size.stalled ? " · waiting for the drive" : " · counting"
        return Format.bytes(size.bytes) + counting
    }
    function contents(): string {
        const walked = [Format.count(size.files ?? 0, "file", "files"), Format.count(size.folders ?? 0, "folder", "folders")]
        if (size.unreadable > 0)
            walked.push(`${Format.number(size.unreadable)} unreadable`)
        return walked.join(", ")
    }
    function kindText(): string {
        if (several) {
            const folders = asked.rows.filter(row => row.kind === "folder").length
            return asked.rows.length < paths.length ? Format.count(paths.length, "item", "items")
                 : folders === paths.length ? Format.count(folders, "folder", "folders")
                 : folders === 0 ? Format.count(paths.length, "file", "files")
                 : `${Format.count(paths.length - folders, "file", "files")}, ${Format.count(folders, "folder", "folders")}`
        }
        return item?.link_target ? "Link" : folder ? "Folder" : facts.kind_text ?? ""
    }
    function where(): string {
        const parents = paths.map(path => Shell.parentPath(path))
        if (!parents.every(parent => parent === parents[0]))
            return "Several folders"
        const names = parents[0].split("/").filter(name => name !== "")
        return names.length === 0 ? "/" : names.slice(-Tokens.propertiesWhereFolders).join(" › ")
    }
    function wasIn(): string {
        const folders = asked.rows.map(row => row.original_folder ?? "")
        return folders.every(folder => folder === folders[0]) ? folders[0] : "Several folders"
    }
    function when(ms: var): string { return ms === null || ms === undefined ? "" : Format.dateTime(new Date(ms)) }

    name: `properties-${key}`
    title: several ? Format.count(paths.length, "item", "items") : trashed ? asked.rows[0].name : Format.baseName(paths[0] ?? "") || "/"
    implicitWidth: Tokens.propertiesWidth
    implicitHeight: several ? Tokens.propertiesSeveralHeight : Tokens.propertiesHeight
    minimumWidth: implicitWidth
    maximumWidth: implicitWidth
    minimumHeight: implicitHeight
    maximumHeight: implicitHeight
    shown: true
    onClosed: app.propertiesClosed(key)
    Component.onCompleted: {
        refresh()
        describe()
    }

    Topic {
        id: sizeTopic
        name: properties.paths.length > 0 ? `props.size/${Core.segment(properties.paths.join(String.fromCharCode(0)))}` : ""
    }
    Shortcut { sequence: "Escape"; enabled: !confirmDialog.isOpen; onActivated: properties.leave() }

    WindowPage {
        id: page
        current: true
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
                x: face.width + Tokens.groupGap
                width: parent.width - x
                anchors.verticalCenter: face.verticalCenter
                WrappedName {
                    width: parent.width
                    role: "title"
                    name: properties.title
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
            PropertiesFact {
                title: "Where"
                value: properties.trashed ? "" : properties.where()
                trail: Component {
                    GlyphButton {
                        glyph: Tokens.glyphCopy
                        tip: "Copy path"
                        onClicked: properties.app.copyPaths(properties.paths)
                    }
                }
            }
            PropertiesFact {
                title: "Was in"
                value: properties.trashed ? properties.wasIn() : ""
                tip: !properties.several && properties.trashed ? Shell.shownPath(properties.asked.rows[0].original ?? "") : ""
            }
            PropertiesFact { title: "Deleted"; value: properties.trashed && !properties.several ? properties.when(properties.asked.rows[0].deleted) : "" }
            PropertiesFact { title: "Size"; value: properties.sizeText() }
            PropertiesFact { title: "Contains"; value: properties.several || properties.folder ? properties.contents() : "" }
            PropertiesFact { title: "On disk"; value: properties.size.on_disk !== undefined ? Format.bytes(properties.size.on_disk) : "" }
            PropertiesFact { title: "Dimensions"; value: properties.facts.width ? `${properties.facts.width} × ${properties.facts.height}` : "" }
            Repeater {
                model: Format.photoFacts(properties.facts.photo ?? null)
                PropertiesFact {
                    required property var modelData
                    title: modelData[0]
                    value: modelData[1]
                }
            }
            PropertiesFact { title: "Points to"; value: properties.item?.link_target ?? "" }
            PropertiesFact { title: "Modified"; value: properties.when(properties.item?.modified) }
            PropertiesFact { title: "Created"; value: properties.when(properties.item?.created) }
            PropertiesFact { title: "Opened"; value: properties.trashed ? "" : properties.when(properties.item?.accessed) }
        }
        PropertiesAccess {
            id: accessPart
            width: page.width
            visible: properties.item !== null && !properties.item.link_target && !properties.trashed
            item: properties.item
            folder: properties.folder
            window: properties.asked.window
            confirm: confirmDialog
            inside: properties.size
            onChanged: properties.refresh()
        }
        Footer {
            visible: properties.notice !== ""
            tone: "danger"
            text: properties.notice
        }
    }

    ConfirmDialog { id: confirmDialog }
}
