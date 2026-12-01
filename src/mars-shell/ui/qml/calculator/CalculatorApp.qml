pragma ComponentBehavior: Bound
import QtQuick

AppWindow {
    id: app
    name: "calculator"
    title: "Calculator"
    implicitWidth: saved.windowWidth
    implicitHeight: saved.windowHeight
    minimumWidth: Tokens.calculatorLeastWidth
    minimumHeight: Tokens.calculatorLeastHeight
    shown: true
    onClosed: Qt.quit()
    onSizeChanged: {
        if (window === null || width < minimumWidth || height < minimumHeight)
            return
        saved.windowWidth = width
        saved.windowHeight = height
    }

    property string loadError
    readonly property bool beingUpdated: loadError !== "" && CalculatorStart.beingUpdated(loadError)

    CalculatorState { id: saved }

    Connections {
        target: DesktopApplication
        function onActivated(activationToken: string): void {
            app.raise(activationToken)
        }
    }

    Loader {
        id: face
        width: app.width
        height: app.height
        focus: true
        Component.onCompleted: setSource("CalculatorFace.qml", { saved: saved })
        onStatusChanged: {
            if (face.status === Loader.Error)
                app.loadError = Qt.createComponent("CalculatorFace.qml").errorString().trim()
        }
    }

    EmptyState {
        visible: face.status === Loader.Error
        anchors.centerIn: parent
        width: app.width
        tone: app.beingUpdated ? "empty" : "danger"
        text: app.beingUpdated ? "Calculator is being updated" : `Calculator couldn't start\n${app.loadError}`
    }
}
