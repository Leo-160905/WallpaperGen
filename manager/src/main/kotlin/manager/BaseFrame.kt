package de.leo160905.manager

import de.leo160905.manager.search.Wallpaper
import java.awt.BorderLayout
import java.awt.Color
import java.awt.Dimension
import java.awt.FlowLayout
import java.awt.Image
import java.awt.Rectangle
import java.awt.Toolkit
import javax.swing.BorderFactory
import javax.swing.ImageIcon
import javax.swing.JButton
import javax.swing.JFrame
import javax.swing.JLabel
import javax.swing.JPanel
import javax.swing.JTextField
import kotlin.math.roundToInt

abstract class BaseFrame(title: String) : JFrame(title) {
    fun getButtonBase(text: String = ""): JButton {
        return JButton(text).apply {
            isFocusPainted = false
            isFocusable = false
            font = this@BaseFrame.font

            background = Color.WHITE
            border = BorderFactory.createLineBorder(Color.BLACK, 3)
        }
    }

    fun getTextFieldBase(): JTextField {
        return JTextField().apply {
            border = BorderFactory.createLineBorder(Color.BLACK, 3)
            font = this@BaseFrame.font
        }
    }

    fun getControlPanelBase(parentPanel: JPanel): JPanel {
        return JPanel().apply {
            val pHeight = parentPanel.preferredSize.height / 2
            val pWidth = parentPanel.preferredSize.width
            preferredSize = Dimension(pWidth, pHeight)
            layout = FlowLayout(FlowLayout.LEFT, pWidth * 1 / 50, pHeight / 4)
            background = parentPanel.background
            font = this@BaseFrame.font
        }
    }
}

abstract class ImageGuiBase(wallpaper: Wallpaper, val controller: Controller): JFrame() {
    val contentPanel = JPanel()
    val controllerPanel = JPanel()
    val screenDim = Toolkit.getDefaultToolkit().screenSize
    val frameHeight = screenDim.height * 7 / 10

    init {
        isUndecorated = true
        defaultCloseOperation = EXIT_ON_CLOSE

        val cp = contentPane
        cp.add(controllerPanel, BorderLayout.NORTH)
        cp.add(contentPanel, BorderLayout.CENTER)

        initContentPanel(wallpaper)

        controller.searchGUI.setCursorToPointer()
    }

    fun initContentPanel(wallpaper: Wallpaper) {
        contentPanel.apply {
            val panelHeight = frameHeight * 9 / 10
            val image = scaleWallpaper(wallpaper, panelHeight)
            preferredSize = Dimension(image.getWidth(null), panelHeight)
            add(JLabel(ImageIcon(image)), BorderLayout.CENTER)
        }
    }

    fun scaleWallpaper (wallpaper: Wallpaper, height: Int): Image {
        val width = wallpaper.size.width / (wallpaper.size.height / height.toFloat())
        return wallpaper.image.getScaledInstance(width.roundToInt(), height, Image.SCALE_SMOOTH)
    }

}

class PreviewGUI(wallpaper: Wallpaper, controller: Controller) : ImageGuiBase(wallpaper, controller) {
    init {
        initControllerPanel(wallpaper)

        pack()
        setLocationRelativeTo(null)
        Toolkit.getDefaultToolkit().sync()
        isVisible = true
    }

    fun initControllerPanel(wallpaper: Wallpaper) {
        controllerPanel.apply {
            preferredSize = Dimension(contentPanel.preferredSize.width, frameHeight * 1 / 10)
            layout = null

            add(downloadButton(this, wallpaper))
            add(returnButton(this))

        }
    }

    fun downloadButton(parentPanel: JPanel, wallpaper: Wallpaper): JButton{
        return controller.searchGUI.getButtonBase().apply {
            text = "download"
            background = Color.GREEN
            val width = if(parentPanel.preferredSize.width > 150) 150 else parentPanel.preferredSize.width
            bounds = Rectangle(
                parentPanel.preferredSize.width / 2 - width - 20,
                frameHeight * 1 / 25,
                width,
                frameHeight * 2 / 50
            )
            addActionListener {
                controller.saveWallpaper(wallpaper)
                this@PreviewGUI.dispose()
            }
        }
    }

    fun returnButton(parentPanel: JPanel): JButton{
        return controller.searchGUI.getButtonBase().apply {
            text = "return"
            background = Color.RED
            val width = if(parentPanel.preferredSize.width > 150) 150 else parentPanel.preferredSize.width
            bounds =
                Rectangle(parentPanel.preferredSize.width / 2 + 20, frameHeight * 1 / 25, width, frameHeight * 2 / 50)
            addActionListener { this@PreviewGUI.dispose() }
        }
    }
}