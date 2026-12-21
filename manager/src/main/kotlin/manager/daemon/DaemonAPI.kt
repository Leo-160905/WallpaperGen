package de.leo160905.manager.socket

import de.leo160905.manager.configHashmap
import de.leo160905.manager.daemon.DaemonStatus
import de.leo160905.manager.daemon.Display
import de.leo160905.manager.logg
import org.json.JSONObject
import java.awt.Dimension
import java.io.File
import java.net.StandardProtocolFamily
import java.net.UnixDomainSocketAddress
import java.nio.channels.Channels
import java.nio.channels.SocketChannel
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.Paths

class DaemonAPI {

    private val runtimeDir = configHashmap.getValue("daemonDir")
    private val address = UnixDomainSocketAddress.of(Path.of(runtimeDir, "wallpaperd.sock"))
    private var messageId = 1

    val displays: ArrayList<Display> = ArrayList()

    init {
        if (!Files.exists(Paths.get("$runtimeDir/wallpaperd.sock"))) startDaemon()

        listConnectedDisplays().forEach { displays.add(it) }
    }

    fun startDaemon(): Int {
        logg.info("Starting Daemon")

        val process = ProcessBuilder("./wallgen-installer.run")
            .directory(File("${configHashmap["daemonDir"]}"))
            .redirectOutput(ProcessBuilder.Redirect.INHERIT)
            .redirectError(ProcessBuilder.Redirect.INHERIT)
            .start()
        val exitCode = process.waitFor()
        return exitCode
    }

    fun ping(): Boolean {
        val result = send(getBaseJSON(CommandTypes.PING))

        return if (result.has("result")) result.getString("result") == "pong" else false
    }

    fun quit() = send(getBaseJSON(CommandTypes.QUIT)).get("result")

    fun listConnectedDisplays(): ArrayList<Display> {
        val response = send(getBaseJSON(CommandTypes.GET_DISPLAYS))

        if (response.getBoolean("ok")) {
            val jsonArray = response.getJSONObject("result").getJSONArray("outputs")

            val resultArr: ArrayList<Display> = ArrayList()

            for (i in 0 until jsonArray.length()) {
                val jsonObject = jsonArray.getJSONObject(i)
                resultArr.add(
                    Display(
                        jsonObject.getString("name"),
                        Dimension(jsonObject.getInt("width"), jsonObject.getInt("height")),
                        jsonObject.getInt("scale")
                    )
                )
            }

            return resultArr
        } else throw Exception(response.getString("error"))
    }

    fun getStatus(): DaemonStatus {
        val result = send(getBaseJSON(CommandTypes.STATUS))
        if (result.getBoolean("ok")) {
            val jsonO = result.getJSONObject("result")
            return DaemonStatus(
                jsonO.getString("version"),
                jsonO.getBoolean("auto_pause"),
                jsonO.getInt("pause_timeout_ms"),
                jsonO.getString("hwdec")
            )
        }
        throw Exception(result.getString("error"))
    }


    fun setWallpaper(path: String, display: String = "", mode: Modes = Modes.FILL, volume: Int = 0) {
        val jsonO = getBaseJSON(CommandTypes.SET_WALLPAPER)
        jsonO.put("path", path)
        if (display != "") jsonO.put("output", display)
        when (mode) {
            Modes.FILL -> jsonO.put("mode", "fill")
            Modes.FIT -> jsonO.put("mode", "fit")
            Modes.STRETCH -> jsonO.put("mode", "stretch")
        }
        if (volume == 0) {
            jsonO.put("mute", true)
            jsonO.put("volume", 0)
        } else {
            jsonO.put("mute", false)
            jsonO.put("volume", if (volume in 0..100) volume else 0)
        }

        val result = send(jsonO)
        logg.info(if (result.getBoolean("ok")) "ok" else result.getString("error"))
    }

    fun clearWallpaperOnDisplay(display: Display?): Boolean {
        if(display == null) {
            return send(getBaseJSON(CommandTypes.CLEAR_WALLPAPER)).getBoolean("ok")
        }
        else {
            return send(getBaseJSON(CommandTypes.CLEAR_WALLPAPER).put("output", display.name)).getBoolean("ok")
        }

    }

    fun getBaseJSON(command: CommandTypes) = JSONObject().apply {
        this.put("id", messageId)

        when (command) {
            CommandTypes.PING -> this.put("cmd", "ping")
            CommandTypes.QUIT -> this.put("cmd", "quit")
            CommandTypes.PAUSE -> this.put("cmd", "pause")
            CommandTypes.RESUME -> this.put("cmd", "resume")
            CommandTypes.STATUS -> this.put("cmd", "get_status")
            CommandTypes.SET_CONFIG -> this.put("cmd", "set_config")
            CommandTypes.GET_CONFIG -> this.put("cmd", "get_config")
            CommandTypes.GET_DISPLAYS -> this.put("cmd", "list_outputs")
            CommandTypes.SET_WALLPAPER -> this.put("cmd", "set_wallpaper")
            CommandTypes.CLEAR_WALLPAPER -> this.put("cmd", "clear_wallpaper")
            CommandTypes.SUBSCRIBE_EVENTS -> this.put("cmd", "subscribe_events")
        }
    }

    fun send(json: JSONObject): JSONObject {
        SocketChannel.open(StandardProtocolFamily.UNIX).use { channel ->
            channel.connect(address)


            val reader = Channels.newReader(channel, Charsets.UTF_8).buffered()
            val writer = Channels.newWriter(channel, Charsets.UTF_8)

            writer.write("$json \n")
            writer.flush()

            messageId += 1

            val result = reader.readLine()

            println(result)

            return if (result.isNotEmpty() && result.startsWith("{")) JSONObject(result) else JSONObject()
        }
    }
}

enum class CommandTypes() {
    PING, SET_WALLPAPER, CLEAR_WALLPAPER, QUIT, GET_DISPLAYS, STATUS, GET_CONFIG, SET_CONFIG, PAUSE, RESUME, SUBSCRIBE_EVENTS
}

enum class Modes() {
    FILL, FIT, STRETCH
}