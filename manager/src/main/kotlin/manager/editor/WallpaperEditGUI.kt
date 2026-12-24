package de.leo160905.manager.editor

import de.leo160905.manager.BaseFrame
import de.leo160905.manager.Controller
import de.leo160905.manager.configHashmap
import de.leo160905.manager.daemon
import de.leo160905.manager.search.Wallpaper
import de.leo160905.manager.search.wallHavenQuery
import de.leo160905.manager.socket.Modes
import java.awt.BorderLayout
import java.awt.Color
import java.awt.Dimension
import java.awt.FlowLayout
import java.awt.Font
import java.awt.Graphics
import java.awt.Graphics2D
import java.awt.Image
import java.awt.Toolkit
import java.awt.image.BufferedImage
import javax.swing.ImageIcon
import javax.swing.JButton
import javax.swing.JComboBox
import javax.swing.JLabel
import javax.swing.JOptionPane
import javax.swing.JPanel

class WallpaperEditGUI(wallpaper: Wallpaper, val controller: Controller) : BaseFrame("Editing ${wallpaper.id}") {

    lateinit var displayChooser: JComboBox<String>
    lateinit var modeChooser: JComboBox<Modes>

    var imagePanel: JPanel
    var controllPanel: JPanel

    val screenDim = Toolkit.getDefaultToolkit().screenSize
    val frameWidth = screenDim.width * 2 / 3

    init {
        defaultCloseOperation = DISPOSE_ON_CLOSE
        isResizable = false
        font = Font("Arial", Font.BOLD, 20)

        val cp = contentPane

        controllPanel = getControllPanel(wallpaper, cp as JPanel)
        imagePanel = getImagePanel(wallpaper)

        cp.add(controllPanel, BorderLayout.NORTH)
        cp.add(imagePanel, BorderLayout.CENTER)

        pack()
        revalidate()
        setLocationRelativeTo(null)
        Toolkit.getDefaultToolkit().sync()
        isVisible = true
    }

    fun getImagePanel(wallpaper: Wallpaper) = object : JPanel() {

        var scaledImage: Image

        init {
            preferredSize = Dimension(frameWidth, screenDim.height * 3 / 5)
            layout = BorderLayout()
            background = Color.ORANGE
            scaledImage = scaleWallpaper(wallpaper, preferredSize)

            repaint()
            revalidate()
            Toolkit.getDefaultToolkit().sync()
        }

        override fun paintComponent(g: Graphics?) {
            super.paintComponent(g)
            val g2d = g as Graphics2D

            g2d.color = Color.ORANGE

            val x = (preferredSize.width - scaledImage.getWidth(null)) / 2
            val y = (preferredSize.height - scaledImage.getHeight(null)) / 2

            g2d.drawImage(scaledImage, x, y, null)
        }

    }

    fun scaleWallpaper(wallpaper: Wallpaper, dim: Dimension): Image {
        val startImage = wallpaper.image
        val iW = startImage.width
        val iH = startImage.height
        var nW: Float
        var nH: Float

        var scale = iW / dim.width.toFloat()
        nW = iW / scale
        nH = iH / scale

        if (nH > dim.height) {
            scale = nH / dim.height.toFloat()
            nW /= scale
            nH /= scale
        }
        return wallpaper.image.getScaledInstance(nW.toInt(), nH.toInt(), Image.SCALE_SMOOTH)
    }

    fun getControllPanel(wallpaper: Wallpaper, parentPanel: JPanel) = getControlPanelBase(parentPanel).apply {
        preferredSize = Dimension(
            frameWidth,
            if (screenDim.height * 1 / 10 >= 100) screenDim.height * 1 / 10 else 100
        )

        val pHeight = preferredSize.height / 2
        val pWidth = preferredSize.width

        add(getUpperControllPanel(pWidth, pHeight, wallpaper))
        add(getLowerControllPanel(pWidth, pHeight, wallpaper))
    }

    fun getUpperControllPanel(pWidth: Int, pHeight: Int, wallpaper: Wallpaper) = JPanel().apply {
        preferredSize = Dimension(pWidth, pHeight)
        layout = FlowLayout(FlowLayout.LEFT, pWidth * 1 / 50, pHeight / 4)
        background = Color.decode("000050")
        font = Font("Arial", Font.BOLD, 12)
        val componentHeight = pHeight / 2

        displayChooser = getDisplaySelect(Dimension(pWidth * 1 / 15, componentHeight), this)
        add(displayChooser)
        modeChooser = getDrawModeSelect(Dimension(pWidth * 1 / 15, componentHeight), this)
        add(modeChooser)

        add(getSetWallpaperButton(Dimension(pWidth * 1 / 10, componentHeight), this, wallpaper))
    }

    fun getLowerControllPanel(pWidth: Int, pHeight: Int, wallpaper: Wallpaper) = JPanel().apply {
        preferredSize = Dimension(pWidth, pHeight)
        layout = FlowLayout(FlowLayout.LEFT, pWidth * 1 / 50, pHeight / 4)
        background = Color.decode("000050")
        font = Font("Arial", Font.BOLD, 12)
        val componentHeight = pHeight / 2

        add(getDeleteButton(Dimension(pWidth * 1 / 10, componentHeight), this, wallpaper))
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

    fun getDeleteButton(size: Dimension, parentPanel: JPanel, wallpaper: Wallpaper) = getButtonBase().apply {
        text = "delete wallpaper"
        background = Color.RED
        preferredSize = size
        font = parentPanel.font

        addActionListener {
            if (JOptionPane.showOptionDialog(
                    null, "Are you sure you want to delete the wallpaper permanently?", "Delete ${wallpaper.id}",
                    JOptionPane.YES_NO_OPTION, JOptionPane.QUESTION_MESSAGE, null, arrayOf("Yes", "Cancel"), "Yes"
                ) == 0
            ) controller.deleteWallpaper(wallpaper)
            this@WallpaperEditGUI.dispose()
        }
    }


    fun getSetWallpaperButton(size: Dimension, parentPanel: JPanel, wallpaper: Wallpaper): JButton {
        return getButtonBase().apply {
            text = "set wallpaper"
            background = Color.WHITE
            preferredSize = size
            font = parentPanel.font

            addActionListener {
                val display = if (displayChooser.selectedItem == "All displays") "" else displayChooser.selectedItem

                if (display == "") {
                    daemon.displays.forEach {
                        daemon.clearWallpaperOnDisplay(it)
                    }
                }

                val path = "${configHashmap["downloadFolder"]}/${wallpaper.id}/image.jpg"
                val mode: Modes = modeChooser.selectedItem as Modes
                if (display != "") daemon.setWallpaper(path, display as String, mode)
                else daemon.setWallpaper(path, mode = mode)
                this@WallpaperEditGUI.dispose()
            }
        }

    }
}