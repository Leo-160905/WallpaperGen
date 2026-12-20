package de.leo160905.manager.editor

import de.leo160905.manager.Controller
import de.leo160905.manager.ImageGuiBase
import de.leo160905.manager.configHashmap
import de.leo160905.manager.daemon
import de.leo160905.manager.search.Wallpaper
import de.leo160905.manager.socket.Modes
import java.awt.Color
import java.awt.Dimension
import java.awt.FlowLayout
import java.awt.Font
import java.awt.Toolkit
import javax.swing.JButton
import javax.swing.JComboBox
import javax.swing.JPanel

class WallpaperEditGUI(wallpaper: Wallpaper, conteoller: Controller) : ImageGuiBase(wallpaper, conteoller) {

    lateinit var displayChooser: JComboBox<String>
    lateinit var modeChooser: JComboBox<Modes>

    init {
        initControllPanel(wallpaper)

        pack()
        setLocationRelativeTo(null)
        Toolkit.getDefaultToolkit().sync()
        isVisible = true
    }

    fun initControllPanel(wallpaper: Wallpaper) {
        controllerPanel.apply {
            val pHeight = frameHeight * 1 / 10
            val pWidth = contentPanel.preferredSize.width
            preferredSize = Dimension(pWidth, pHeight)
            layout = FlowLayout(FlowLayout.LEFT, pWidth * 1 / 50, pHeight / 4)
            background = Color.YELLOW
            font = Font("Arial", Font.BOLD, 12)

            displayChooser = getDisplaySelect(Dimension(pWidth * 1/15, pHeight / 3),this)
            add(displayChooser)
            modeChooser = getDrawModeSelect(Dimension(pWidth * 1/15, pHeight / 3),this)
            add(modeChooser)

            add(setWallpaperButton(Dimension(pWidth * 1/10, pHeight / 3),this, wallpaper))
        }
    }

    fun getDisplaySelect(size: Dimension, parentPanel: JPanel): JComboBox<String> {
        return JComboBox<String>().apply {
            background = Color.WHITE
            preferredSize = size
            font = parentPanel.font

            addItem("All displays")
            daemon.displays.forEach {
                addItem(it.name)
            }
        }
    }
    fun getDrawModeSelect(size: Dimension, parentPanel: JPanel): JComboBox<Modes> {
        return JComboBox<Modes>().apply {
            background = Color.WHITE
            preferredSize = size
            font = parentPanel.font

            addItem(Modes.FILL)
            addItem(Modes.FIT)
            addItem(Modes.STRETCH)

        }
    }

    fun setWallpaperButton(size: Dimension, parentPanel: JPanel, wallpaper: Wallpaper): JButton {
        return controller.searchGUI.getButtonBase().apply {
            text = "set wallpaper"
            background = Color.WHITE
            preferredSize = size
            font = parentPanel.font

            addActionListener {
                val path = "${configHashmap["downloadFolder"]}/${wallpaper.id}/image.jpg"
                val display = if(displayChooser.selectedItem == "All displays") "" else displayChooser.selectedItem
                val mode: Modes = modeChooser.selectedItem as Modes
                if(display != "") daemon.setWallpaper(path, display as String, mode )
                else daemon.setWallpaper(path, mode = mode)
                this@WallpaperEditGUI.dispose()
            }
        }

    }
}