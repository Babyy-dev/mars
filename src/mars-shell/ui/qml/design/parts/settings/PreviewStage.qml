pragma ComponentBehavior: Bound
import QtQuick

Item {
    required property real sharpness

    enabled: false
    layer.enabled: true
    layer.mipmap: true
    layer.smooth: true
    layer.textureSize: Qt.size(Math.ceil(width * sharpness), Math.ceil(height * sharpness))
}
