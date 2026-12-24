package de.leo160905.manager

import de.leo160905.manager.editor.LibraryGUI
import de.leo160905.manager.editor.WallpaperEditGUI
import de.leo160905.manager.search.SearchGUI
import de.leo160905.manager.search.ThumbnailLoadingThread
import de.leo160905.manager.search.WallHaven
import de.leo160905.manager.search.Wallpaper
import de.leo160905.manager.search.Worksignal
import de.leo160905.manager.search.searchThread
import de.leo160905.manager.search.wallHavenQuery
import java.awt.Dimension
import java.awt.image.BufferedImage
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.LinkedBlockingQueue
import javax.imageio.ImageIO
import javax.swing.ImageIcon
import javax.swing.JOptionPane
import javax.swing.SwingUtilities
import javax.swing.UIManager

class Controller {
    val wallHaven = WallHaven(configHashmap["apiKey"].toString())
    val thumbnailWorkQueue = LinkedBlockingQueue<Worksignal>()
    val finishedWallpaperHashmap = ConcurrentHashMap<String, Wallpaper>()
    val backgroundSearchThreads: ArrayList<Thread> = ArrayList()
    lateinit var searchThread: searchThread
    var searchGUI: SearchGUI
    var libraryGUI: LibraryGUI
    var thumbnailWidth = 0


    //var savedWallpapers: ArrayList<Wallpaper> = ArrayList()

    init {
        if (configHashmap["startupMode"] == StartupMode.LIBRARY.name) {
            println("Library")
            searchGUI = SearchGUI(this, false)
            libraryGUI = LibraryGUI(this, true)
            distributeSavedPicturesToLibraryPanel()
        } else {
            println("search")
            searchGUI = SearchGUI(this, true)
            libraryGUI = LibraryGUI(this, false)
            distributeSavedPicturesToLibraryPanel()
        }

    }

    fun search(query: wallHavenQuery, pageFilter: String) {
        val minMaxPage: Pair<Int, Int>
        if (checkPageFilter(pageFilter)) {
            minMaxPage = pageFilter.split("..").map { it.toInt() }.toPair()
        } else throw (Exception("Regex wasn't correct exception"))

        println("Now Searching for: ${query.query}")

        reset()

        println(backgroundSearchThreads.size)
        searchThread = searchThread(query, thumbnailWorkQueue, wallHaven, minMaxPage)
        val scrollbarWidth = UIManager.getInt("ScrollBar.width").let { if (it > 0) it else 16 }
        val thumbnailWidth = (searchGUI.contentPanel.width - scrollbarWidth - 10) / 3
        for (i in 0..<4) {
            backgroundSearchThreads.add(
                Thread(
                    ThumbnailLoadingThread(
                        "${i + 1}",
                        wallHaven,
                        finishedWallpaperHashmap,
                        thumbnailWorkQueue,
                        thumbnailWidth,
                        this
                    )
                )
            )
        }
        searchThread.start()
        backgroundSearchThreads.forEach { it.start() }
        println("----------------------------------------------------------------------------------------------------------------")
    }

    fun reset() {
        if (backgroundSearchThreads.isNotEmpty()) {
            searchThread.stopThread = true
            backgroundSearchThreads.forEach { it.interrupt() }
            backgroundSearchThreads.forEach { it.join() }
            searchThread.join()
            backgroundSearchThreads.clear()
        }

        println("Exsisting Threads: ${backgroundSearchThreads.size}")

        thumbnailWorkQueue.clear()
        finishedWallpaperHashmap.clear()
        searchGUI.removePictures()
    }

    fun handelSelectedPicture(id: String) {
        searchGUI.setCursorToLoading()
        val wallpaperItem = finishedWallpaperHashmap[id]
        if (wallpaperItem != null) {
            println("loads Picture")
            val bytes = wallHaven.getImage(wallpaperItem.imageURL)
            wallpaperItem.imageBytes = bytes
            wallpaperItem.image = ImageIO.read(ByteArrayInputStream(bytes))
            wallpaperItem.size = Dimension(wallpaperItem.image.width, wallpaperItem.image.height)
            println(wallpaperItem.size.toString())
            PreviewGUI(wallpaperItem, this)
        }
    }

    fun deleteWallpaper(wallpaper: Wallpaper) {
        println("now deleting ${wallpaper.id}")
        libraryGUI.picturesGridPanel.components.forEach {
            if (it.name == wallpaper.id) {
                libraryGUI.picturesGridPanel.remove(it)
                libraryGUI.revalidatePics()
                return@forEach
            }
        }
        downloads.deleteImage(wallpaper)
        val file = File("${configHashmap["downloadFolder"]}/${wallpaper.id}")
        file.deleteRecursively()
    }

    fun saveWallpaper(wallpaper: Wallpaper) {
        if(downloads.contains(wallpaper.id)) {
            JOptionPane.showMessageDialog(null, "This image is Already in your Library", "", JOptionPane.ERROR_MESSAGE)
            return
        }

        saveImage(wallpaper.imageBytes, wallpaper.id)
        wallpaper.thumbnail = saveThumbnailAndReturnBufferedImage(wallpaper)
        saveDownloads(wallpaper)
        addSavedWallpaperToLibrary(wallpaper)

        val options = arrayOf("Yes", "No")
        val answer = JOptionPane.showOptionDialog(null, "Image downloaded. Would you like to edit?", "Downloaded ${wallpaper.id}",
            JOptionPane.YES_OPTION, JOptionPane.QUESTION_MESSAGE, null, options, options[0])
        if(answer == 0) WallpaperEditGUI(wallpaper, this)
    }

    fun saveDownloads(wallpaper: Wallpaper) {
        val fos = FileOutputStream(File("${configHashmap.getValue("downloadFolder")}/${wallpaper.id}/image.conf"))
        fos.write("id=${wallpaper.id}\n".toByteArray())
        fos.write("image=${wallpaper.imageURL}\n".toByteArray())
        fos.write("thumbnail=${wallpaper.thumbnailURL}\n".toByteArray())
        fos.close()
    }

    fun saveImage(bytes: ByteArray, id: String) {
        val wallpaperFolder = File("${configHashmap["downloadFolder"]}/$id")
        wallpaperFolder.mkdir()

        val wallpaper = File("${wallpaperFolder.path}/image.jpg")
        val fos = FileOutputStream(wallpaper)
        fos.write(bytes)
        fos.close()
    }

    fun saveThumbnailAndReturnBufferedImage(wallpaperItem: Wallpaper): BufferedImage {
        val thumbnailImage = wallHaven.loadScaledThumbnail(wallpaperItem, thumbnailWidth).image
        val bi = BufferedImage(
            thumbnailImage.getWidth(null),
            thumbnailImage.getHeight(null),
            BufferedImage.TYPE_INT_RGB
        )

        val g2d = bi.createGraphics()
        g2d.drawImage(thumbnailImage, 0, 0, null)
        g2d.dispose()
        ImageIO.write(bi, "PNG", File("${configHashmap["downloadFolder"]}/${wallpaperItem.id}/thumbnail.png"))
        return bi
    }

    fun setThumbnailOnGui(item: Wallpaper, thumbnail: ImageIcon) {
        searchGUI.createPictureButton(thumbnail, item.id)
    }

    fun openPictureLibrary() {
        searchGUI.isVisible = false
        libraryGUI.isVisible = true
    }

    fun openSeachFrame() {
        searchGUI.isVisible = true
        libraryGUI.isVisible = false
    }

    fun <T> List<T>.toPair(): Pair<T, T> {
        if (this.size >= 2) return Pair(this[0], this[1])
        else throw (Exception("not enough elements for creating pair"))
    }

    fun checkPageFilter(filter: String): Boolean {
        val regex = Regex("""\d+\.\.-?\d+""")
        if (filter.matches(regex)) {
            println(filter)
            val pages: Pair<Int, Int> = filter.split("..").map { it.toInt() }.toPair()
//            println("${pages.first} : ${pages.second}")
            return ((pages.first <= pages.second) xor (pages.second == -1)) && pages.first > 0
        }
        return false
    }

    fun getMaxPageOfQuery(query: wallHavenQuery): Int {
        return wallHaven.getNumberOfPagesOfQuery(query)
    }

    fun distributeSavedPicturesToLibraryPanel() {
        val thread = Thread {
            println("Loading all locally saved wallpaper")
            SwingUtilities.invokeLater { libraryGUI.setCursorToLoading() }

            val scrollbarWidth = UIManager.getInt("ScrollBar.width").let { if (it > 0) it else 16 }
            thumbnailWidth = (libraryGUI.contentPanel.width - scrollbarWidth - 10) / 3

            if (isEveryFileExistent()) loadAllSavedPictures()

            SwingUtilities.invokeLater { libraryGUI.setCursorToPointer() }
        }

        thread.start()
    }

    fun isEveryFileExistent(): Boolean {

        if (downloads.size() > 0) {
            val downloadsFolder = File(configHashmap["downloadFolder"].toString()).list() ?: return false

            downloadsFolder.forEach { id ->
                val imageFolder = File("${configHashmap["downloadFolder"]}/$id").list()
                val imageConfigFile = File("${configHashmap["downloadFolder"]}/$id/image.conf")
                val fis = FileInputStream(imageConfigFile)
                val wallpaper = getWallpaperFromConfig(fis.readAllBytes().toString(Charsets.UTF_8))

                if (imageFolder == null) downloads.addMissingImage(wallpaper)
                else if (imageFolder!!.isEmpty()) downloads.addMissingImage(wallpaper)
                else if (!imageFolder.contains("image.jpg") || !imageFolder.contains("thumbnail.png")) downloads.addMissingImage(
                    wallpaper
                )
                else downloads.add(wallpaper)
            }

            if (downloads.isAFileMissing()) {
                println(downloads.getMissingImages()[0])
                logg.severe("An imagefile is missing")
                // TODO Handle Missing FIle
                return false
            }
            return true
        }

        return false
    }

    fun loadAllSavedPictures() {
        val downloadsFolder = File(configHashmap["downloadFolder"].toString()).list()
        val thumbnailHashMap: HashMap<String, File> = HashMap()

        if (downloadsFolder == null) throw Exception("Couldn't read download or thumbnail folder")

        downloadsFolder.forEach { id ->
            val thumbnail = File("${configHashmap["downloadFolder"]}/$id/thumbnail.png")
            thumbnailHashMap[id] = thumbnail

            val image = File("${configHashmap["downloadFolder"]}/$id/image.jpg")

            println("now loading ${image.name}")

            val wallpaper = Wallpaper(id, "", "")
            wallpaper.image = ImageIO.read(image)
            wallpaper.thumbnail = ImageIO.read(thumbnailHashMap[id])
            wallpaper.thumbnailDimension = Dimension(wallpaper.thumbnail.width, wallpaper.thumbnail.height)
            wallpaper.size = Dimension(wallpaper.image.width, wallpaper.image.height)
            addSavedWallpaperToLibrary(wallpaper)
        }
    }


    fun addSavedWallpaperToLibrary(wallpaper: Wallpaper) {
        val resizedThumbnail = wallHaven.scaleImageIcon(ImageIcon(wallpaper.thumbnail), thumbnailWidth, wallpaper)
        downloads.add(wallpaper)

        libraryGUI.createPictureButton(resizedThumbnail, wallpaper)
    }
}