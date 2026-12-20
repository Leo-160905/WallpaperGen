package de.leo160905.manager.daemon

data class DaemonStatus(val version: String, val autoPause: Boolean, val pauseTimeOutMS: Int, val hwdec: String)
