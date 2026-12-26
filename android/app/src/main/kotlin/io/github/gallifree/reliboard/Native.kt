package io.github.gallifree.reliboard

import android.view.Surface

/**
 * The keyboard itself, written in Rust: see crates/android/src/lib.rs, which
 * must be changed together with this file.
 *
 * Main thread only. Every function throws a RuntimeException on failure.
 */
internal object Native {
    init {
        System.loadLibrary("reliboard")
    }

    const val DOWN = 0
    const val MOVE = 1
    const val UP = 2
    const val CANCEL = 3

    const val TEXT = 0
    const val LITERAL = 1
    const val PRIVATE = 2

    /** [load] must be called before anything is written. */
    external fun create(settings: String): Long
    external fun destroy(handle: Long)

    /** The language in the settings, as in the names of the dictionaries. */
    external fun language(handle: Long): String

    /** Returns false if it went back to French, which is then to be loaded. */
    external fun load(handle: Long, dictionary: String, learned: String): Boolean

    /** The language whose dictionary is to be downloaded, or null. */
    external fun download(handle: Long): String?
    external fun installed(handle: Long, language: String, installed: Boolean)

    /** Colors are ARGB, or 0 to use the keyboard's own. */
    external fun configure(
        handle: Long,
        density: Float,
        dark: Boolean,
        accentOnLight: Int,
        accentOnDark: Int,
    )

    external fun start(
        handle: Long,
        kind: Int,
        symbols: Boolean,
        enter: Int,
        before: String,
        learning: Boolean,
    )

    external fun stop(handle: Long)

    /** Returns whether the text was changed by something else than us. */
    external fun sync(handle: Long, before: String): Boolean

    external fun surface(handle: Long, surface: Surface?)
    external fun touch(handle: Long, finger: Int, phase: Int, x: Float, y: Float, seconds: Double)

    /** Draws, and returns in how many seconds to do it again, or -1. */
    external fun frame(handle: Long, width: Int, height: Int, seconds: Double): Double
    external fun height(handle: Long): Int
    external fun background(handle: Long): Int

    /** Edits to apply: see Edit::encode in crates/core/src/editor.rs. */
    external fun edits(handle: Long): String
    external fun haptic(handle: Long): Boolean

    /** To be saved, or null if nothing changed. */
    external fun settings(handle: Long): String?
    external fun learned(handle: Long): String?
}
