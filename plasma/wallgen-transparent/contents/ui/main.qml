import QtQuick
import org.kde.plasma.plasmoid

WallpaperItem {
    // Nichts zeichnen, und das Desktop-Fenster durchsichtig machen
    Component.onCompleted: {
        if (Window.window) {
            Window.window.color = "transparent"
        }
    }
}
