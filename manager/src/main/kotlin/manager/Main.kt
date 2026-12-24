package de.leo160905.manager

import de.leo160905.manager.socket.DaemonAPI
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.logging.Logger
import javax.swing.Icon
import javax.swing.ImageIcon
import kotlin.system.exitProcess


val configHashmap = HashMap<String, String>()
val downloads = Downloads()
lateinit var daemon: DaemonAPI
val logg = Logger.getLogger("manager")
var appIcon: ImageIcon = ImageIcon()

fun main() {

    val homeDir = System.getProperty("user.home")
    val pixoraBaseDir = "$homeDir/.pixora"
    val pixoraConfigDir = "$pixoraBaseDir/config.d"
    val pixoraConfigFile = "$pixoraConfigDir/settings.conf"

    if (!File(pixoraConfigDir).exists()) {
        println("making confid dir")
        File(pixoraConfigDir).mkdirs()
    }

    configHashmap["configFolder"] = pixoraConfigDir
    configHashmap["daemonDir"] = "$pixoraBaseDir/.wallGen"

    var file = File(pixoraConfigFile)

    if (!file.exists()) {

        print("enter api key: ")
        configHashmap["apiKey"] = readln()

        print("enter preferred Download folder (leave empty for default: ")
        var input = readln()
        configHashmap["downloadFolder"] = if (input != "") input else "$pixoraBaseDir/downloads"

        configHashmap["startupMode"] = StartupMode.LIBRARY.name

        val fos = FileOutputStream(file)
        configHashmap.forEach { (key, value) -> fos.write("$key=$value\n".toByteArray()) }
        fos.close()
    }
    else {
        val fis = FileInputStream(file)
        val content = fis.readBytes().toString(Charsets.UTF_8)
        getHashmapFromConfig(content).forEach { (k, v) -> configHashmap[k] = v }
    }


    if (!File(configHashmap.getValue("downloadFolder")).exists()) {
        println("making download dir")
        File(configHashmap.getValue("downloadFolder")).mkdirs()
    }

    daemon = DaemonAPI()
    daemon.ping()
    logg.info("Socket connection established")

    Controller()
}