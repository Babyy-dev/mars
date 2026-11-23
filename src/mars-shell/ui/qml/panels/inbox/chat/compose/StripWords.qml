pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: words

    property string heading
    property string line
    property string headingRole: "sub"

    Txt {
        width: words.width
        role: words.headingRole
        text: words.heading
        elide: Text.ElideRight
    }
    Txt {
        width: words.width
        text: words.line.split(/\s+/).join(" ").trim()
        elide: Text.ElideRight
    }
}
