package de.leo160905.manager

import de.leo160905.manager.socket.Sock
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.logging.Logger


val configHashmap = HashMap<String, String>()
val downloads = Downloads()
lateinit var sock: Sock
val logg = Logger.getLogger("manager")

fun main() {

    val homeDir = System.getProperty("user.home")
    val pixoraBaseDir = "$homeDir/.pixora"
    val pixoraConfigDir = "$pixoraBaseDir/config.d"
    val pixoraConfigFile = "$pixoraConfigDir/settings.conf"
    val pixoraDownloadlistFile = "$pixoraConfigDir/downloads"

    if (!File(pixoraConfigDir).exists()) {
        println("making confid dir")
        File(pixoraConfigDir).mkdirs()
    }

    configHashmap["configFolder"] = pixoraConfigDir
    configHashmap["downloadList"] = pixoraDownloadlistFile

    var file = File(pixoraConfigFile)

    if (!file.exists()) {

        print("enter api key: ")
        configHashmap["apiKey"] = readln()

        print("enter preferred Download folder (leave empty for default: ")
        var input = readln()
        configHashmap["downloadFolder"] = if (input != "") input else "$pixoraBaseDir/downloads"


        print("enter preferred Thumbnail folder (leave empty for default: ")
        input = readln()
        configHashmap["thumbnailFolder"] = if (input != "") input else "$pixoraBaseDir/thumbnails"

        configHashmap["startupMode"] = StartupMode.LIBRARY.name

        val fos = FileOutputStream(file)
        configHashmap.forEach { (key, value) -> fos.write("$key=$value\n".toByteArray()) }
        fos.close()
    }
    else {
        val fis = FileInputStream(file)
        val content = fis.readBytes().toString(Charsets.UTF_8)
        println(content)
        getHashmapFromConfig(content).forEach { (k, v) -> configHashmap[k] = v }
        println(configHashmap.toString())
    }


    if (!File(configHashmap.getValue("downloadFolder")).exists()) {
        println("making download dir")
        File(configHashmap.getValue("downloadFolder")).mkdirs()
    }
    if (!File(configHashmap.getValue("thumbnailFolder")).exists()) {
        println("making thumbnail dir")
        File(configHashmap.getValue("thumbnailFolder")).mkdirs()
    }

    file = File(pixoraDownloadlistFile)

    if (!file.exists()) {
        file.createNewFile()
    }
    else {
        val fis = FileInputStream(file)
        val content = fis.readBytes().toString(Charsets.UTF_8)
        downloads.loadStringToImages(content)
    }

    sock = Sock()
    if(!sock.ping()) throw Exception("Socket not available, please restart Pixora socket")
    logg.info("Socket connection established")
    

    Controller()
}