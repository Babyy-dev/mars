pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: surface

    name: "wallpaper"
    layer: LayerSurface.Background
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorBottom | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    exclusiveZone: -1
    keyboard: LayerSurface.KeyboardNone
    inputTransparent: true
    shown: picture.ready

    Topic { id: wallpaperTopic; name: "wallpaper" }

    WallpaperPicture {
        id: picture
        width: surface.screenSize.width
        height: surface.screenSize.height
        wallpaper: wallpaperTopic.data
    }
}
