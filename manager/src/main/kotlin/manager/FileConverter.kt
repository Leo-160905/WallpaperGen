package de.leo160905.manager

import de.leo160905.manager.search.Wallpaper
import java.io.File

fun getHashmapFromConfig(content: String): HashMap<String, String> {
    val hashmap = HashMap<String, String>()
    content.split("\n").forEach {
        if (it != "") {
            hashmap[it.split("=").first()] = it.split("=").last()
        }
    }
    return hashmap
}

fun getWallpaperFromConfig(content: String): Wallpaper {
    var name = ""
    var imageURL = ""
    var thumbnailURL = ""

    content.split("\n").forEach {
        val setting = it.split("=")
        when (setting.first()) {
            "name" -> name = setting.last()
            "image" -> imageURL = setting.last()
            "thumbnail" -> thumbnailURL = setting.last()
        }
    }
    return Wallpaper(name, imageURL, thumbnailURL)
}
class Downloads {
    private val images: ArrayList<Wallpaper> = ArrayList()
    private val missingImages: ArrayList<Wallpaper> = ArrayList()

    override fun toString(): String {
        var result = ""
        images.forEach {
            result += "id:${it.id},image:${it.imageURL},thumbnail:${it.thumbnailURL};"
        }
        return result.removeSuffix(";")
    }

    fun add(wallpaper: Wallpaper) {
        images.add(wallpaper)
    }

    fun getImageIDs() = images.map { it.id }

    fun deleteImage(wallpaper: Wallpaper) {
        images.remove(wallpaper)
    }

    fun deleteImage(id:String) {
        images.removeIf { it.id == id }
    }

    fun size(): Int {
        val folder = File(configHashmap["downloadFolder"].toString()).list()
        return folder.size
    }

    fun getIndex(id: String): Int {
        images.forEachIndexed { index, it ->  if(it.id == id) return index}
        return -1
    }

    fun addMissingImage(wallpaper: Wallpaper) {
        missingImages.add(wallpaper)
    }

    fun isAFileMissing() = missingImages.isNotEmpty()
    fun getMissingImages() = missingImages

    fun contains(id: String) = images.any { it.id == id }

    fun getWallpaper(id: String) = images[images.indexOfFirst { it.id == id }]
}