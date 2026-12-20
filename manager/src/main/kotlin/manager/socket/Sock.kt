package de.leo160905.manager.socket

import de.leo160905.manager.configHashmap
import org.json.JSONObject
import java.net.StandardProtocolFamily
import java.net.UnixDomainSocketAddress
import java.nio.channels.Channels
import java.nio.channels.SocketChannel
import java.nio.file.Path

class Sock {

    private val runtimeDir = configHashmap.getValue("configFolder")
    private val address = UnixDomainSocketAddress.of(Path.of(runtimeDir, "wallpaperd.sock"))
    private var messageId = 1


    fun startPixoraDeamon() {

    }
    fun ping(): Boolean {
        val result = send(commandbuilder(CommandTypes.PING))

        return if(result.has("result")) result.getString("result") == "pong" else false
    }

    fun commandbuilder(command: CommandTypes, message: String = "") = JSONObject().apply {
        this.put("id", messageId)

        when (command) {
            CommandTypes.PING -> this.put("cmd", "ping")
            CommandTypes.ECHO -> {
                this.put("cmd", "echo")
                this.put("echo", message)
            }

            CommandTypes.SETWALLPAPER -> TODO()
            CommandTypes.UNSETWALLPAPER -> TODO()
            CommandTypes.STOP -> TODO()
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

            println (result)

            return if (result.isNotEmpty() && result.startsWith("{")) JSONObject(result) else JSONObject()
        }
    }
}

enum class CommandTypes() {
    PING, ECHO, SETWALLPAPER, UNSETWALLPAPER, STOP
}