package de.leo160905.manager

import de.leo160905.manager.search.Wallpaper

fun getHashmapFromConfig(content: String): HashMap<String, String> {
    val hashmap = HashMap<String, String>()
    content.split("\n").forEach {
        if (it != "") {
            hashmap[it.split("=").first()] = it.split("=").last()
        }
    }
    return hashmap
}

class Downloads {
    private val images: ArrayList<Wallpaper> = ArrayList()
    private val missingImages: ArrayList<Wallpaper> = ArrayList()

    fun loadStringToImages(s: String) {

        val list = s.split("\n").joinToString("").split(";")
        list.forEach {
            val image = it.split(",")
            if (image[0].startsWith("id") && image[1].startsWith("image") && image[2].startsWith("thumbnail")) {
                images.add(Wallpaper(image[0].removePrefix("id:"), image[1].removePrefix("image:"), image[2].removePrefix("thumbnail:")))
            }
        }

    }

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

    fun size() = images.size

    fun getIndex(id: String): Int {
        images.forEachIndexed { index, it ->  if(it.id == id) return index}
        return -1
    }

    fun setImageMissing(id: String) {
        missingImages.add(images[getIndex(id)])
        images.removeAt(getIndex(id))
    }

    fun isAFileMissing() = missingImages.isNotEmpty()
}