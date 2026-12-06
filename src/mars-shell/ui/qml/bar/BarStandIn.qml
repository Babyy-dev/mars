pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: standIn

    required property var face
    readonly property color tone: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    readonly property string glyph: face.glyph ?? ""

    width: look.width
    height: Tokens.barModuleHeight

    Loader {
        id: look
        sourceComponent: standIn.face.clawd ? clawdLook : glyphLook
    }

    Component {
        id: clawdLook
        BarModule {
            status: false
            icon: Component {
                Clawd {
                    size: Tokens.barClawdSize
                    color: standIn.tone
                }
            }
        }
    }
    Component {
        id: glyphLook
        BarModule {
            status: standIn.glyph !== "" && text === ""
            glyph: standIn.glyph
            glyphColor: standIn.tone
            text: standIn.face.text ?? (standIn.glyph === "" ? standIn.face.name : "")
            textColor: standIn.tone
            hasText: text !== ""
        }
    }
}
