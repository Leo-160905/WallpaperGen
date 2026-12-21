package de.leo160905.manager.daemon

import java.awt.Dimension

data class Display (val name: String, val dimension: Dimension, val scale: Int, val hwdec: String = "")