package io.github.gallifree.reliboard

import android.content.res.Configuration
import android.inputmethodservice.InputMethodService
import android.os.Build
import android.text.InputType
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.FrameLayout
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/** What Android requires to be written in Kotlin. All the rest is in Rust. */
class KeyboardService : InputMethodService() {
    private var handle = 0L
    private var view: KeyboardView? = null
    private var root: FrameLayout? = null

    /** Language of the dictionary in use, and of the words to learn. */
    private var language = ""

    /** Cursor position according to the application, -1 if unknown. */
    private var cursor = -1

    override fun onCreate() {
        super.onCreate()
        handle = Native.create(read(SETTINGS))
        for (name in filesDir.list().orEmpty()) {
            val code = name.removeSurrounding("dictionary-", ".txt")
            if (code != name) Native.installed(handle, code, true)
        }
        load()
        configure()
    }

    override fun onDestroy() {
        super.onDestroy()
        save()
        view?.release()
        Native.destroy(handle)
        handle = 0L
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        // First, for the view that super creates to have the right size.
        configure()
        super.onConfigurationChanged(newConfig)
    }

    private fun load() {
        language = Native.language(handle)
        if (!Native.load(handle, read(dictionary(language)), read(learned(language)))) load()
    }

    private fun download(language: String) {
        thread {
            val installed = try {
                fetch(language)
                true
            } catch (error: IOException) {
                Log.e(TAG, "Cannot download the dictionary $language", error)
                false
            }
            mainExecutor.execute {
                if (handle != 0L) {
                    Native.installed(handle, language, installed)
                    view?.requestFrame()
                }
            }
        }
    }

    private fun fetch(language: String) {
        val connection = URL("$DICTIONARIES/$language.txt").openConnection() as HttpURLConnection
        connection.connectTimeout = TIMEOUT
        connection.readTimeout = TIMEOUT
        try {
            val status = connection.responseCode
            if (status != HttpURLConnection.HTTP_OK) throw IOException("HTTP status $status")
            replace(dictionary(language)) { draft ->
                connection.inputStream.use { from -> draft.outputStream().use { from.copyTo(it) } }
            }
        } finally {
            connection.disconnect()
        }
    }

    private fun configure() {
        val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        val hasAccents = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
        Native.configure(
            handle,
            resources.displayMetrics.density,
            night == Configuration.UI_MODE_NIGHT_YES,
            if (hasAccents) getColor(android.R.color.system_accent1_600) else 0,
            if (hasAccents) getColor(android.R.color.system_accent1_200) else 0,
        )
    }

    override fun onCreateInputView(): View {
        view?.release()
        val keyboard = KeyboardView(this, handle)
        val frame = FrameLayout(this)
        frame.addView(keyboard)
        // Recent versions of Android draw the keyboard behind the navigation
        // bar. On the others, this inset was already taken care of and is 0.
        // The caption bar is where Android puts its own buttons, to hide the
        // keyboard or to choose another: it is taller than the gesture bar.
        frame.setOnApplyWindowInsetsListener { v, insets ->
            val types = WindowInsets.Type.navigationBars() or WindowInsets.Type.captionBar()
            val bars = insets.getInsets(types)
            v.setPadding(bars.left, 0, bars.right, bars.bottom)
            WindowInsets.CONSUMED
        }
        view = keyboard
        root = frame
        matchSystemBar()
        return frame
    }

    private fun matchSystemBar() {
        val color = Native.background(handle)
        root?.setBackgroundColor(color)
        val window = window?.window ?: return
        @Suppress("DEPRECATION") // Ignored where it has no effect anymore.
        window.navigationBarColor = color
        val light = WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        val isLight = color and 0xff > 0x80
        window.insetsController?.setSystemBarsAppearance(if (isLight) light else 0, light)
    }

    /** Never cover the whole screen in landscape. */
    override fun onEvaluateFullscreenMode() = false

    override fun onStartInputView(info: EditorInfo, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        cursor = if (info.initialSelStart == info.initialSelEnd) info.initialSelEnd else -1
        val type = info.inputType and InputType.TYPE_MASK_CLASS
        val numeric = type == InputType.TYPE_CLASS_NUMBER ||
            type == InputType.TYPE_CLASS_PHONE ||
            type == InputType.TYPE_CLASS_DATETIME
        val learning = info.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING == 0
        val before = info.getInitialTextBeforeCursor(CONTEXT, 0)?.toString().orEmpty()
        Native.start(handle, kindOf(info), numeric, enterIcon(info), before, learning)
        view?.requestFrame()
    }

    override fun onWindowShown() {
        super.onWindowShown()
        // Going from a field to another may hide and show the window so fast that
        // Android only tells the view about the former: it would stay empty.
        view?.dispatchWindowVisibilityChanged(View.VISIBLE)
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        super.onFinishInputView(finishingInput)
        Native.stop(handle)
        save()
    }

    override fun onUpdateSelection(
        oldSelStart: Int,
        oldSelEnd: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
    ) {
        super.onUpdateSelection(
            oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd,
        )
        cursor = if (newSelStart == newSelEnd) newSelEnd else -1
        // This mostly reports our own edits. The text tells them apart from a
        // tap in the text or from an application that empties its field.
        val connection = currentInputConnection ?: return
        val before = connection.getTextBeforeCursor(CONTEXT, 0) ?: return
        if (Native.sync(handle, before.toString())) {
            connection.finishComposingText()
        }
        view?.requestFrame()
    }

    /** Carries out what the last touches or the last frame decided. */
    internal fun flush() {
        if (Native.haptic(handle)) {
            view?.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        }
        val edits = Native.edits(handle)
        if (edits.isNotEmpty()) {
            currentInputConnection?.let { apply(edits.split(SEPARATOR), it) }
        }
        Native.settings(handle)?.let { settings ->
            write(SETTINGS, settings)
            if (Native.language(handle) != language) {
                save()
                load()
            }
            matchSystemBar()
            view?.requestLayout()
        }
        Native.download(handle)?.let(::download)
    }

    private fun apply(edits: List<String>, connection: InputConnection) {
        connection.beginBatchEdit()
        for (edit in edits) {
            val argument = edit.drop(1)
            when (edit.first()) {
                'p' -> connection.setComposingText(argument, 1)
                'c' -> connection.commitText(argument, 1)
                'b' -> sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
                'd' -> connection.deleteSurroundingTextInCodePoints(argument.toInt(), 0)
                'm' -> moveCursor(argument.toInt(), connection)
                'e' -> if (!sendDefaultEditorAction(true)) {
                    sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
                }
            }
        }
        connection.endBatchEdit()
    }

    private fun moveCursor(by: Int, connection: InputConnection) {
        if (cursor >= 0) {
            cursor = (cursor + by).coerceAtLeast(0)
            connection.setSelection(cursor, cursor)
        } else {
            val key = if (by < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT
            repeat(kotlin.math.abs(by)) { sendDownUpKeyEvents(key) }
        }
    }

    private fun kindOf(info: EditorInfo): Int {
        val type = info.inputType
        // Numbers have nothing to suggest, and terminals ask for raw keys.
        if (type and InputType.TYPE_MASK_CLASS != InputType.TYPE_CLASS_TEXT) return Native.PRIVATE
        if (type and InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS != 0 && !isPassword(type)) {
            return Native.LITERAL
        }
        return when (type and InputType.TYPE_MASK_VARIATION) {
            InputType.TYPE_TEXT_VARIATION_URI,
            InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
            InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS,
            InputType.TYPE_TEXT_VARIATION_FILTER,
            -> Native.LITERAL
            else -> if (isPassword(type)) Native.PRIVATE else Native.TEXT
        }
    }

    private fun isPassword(type: Int) = when (type and InputType.TYPE_MASK_VARIATION) {
        InputType.TYPE_TEXT_VARIATION_PASSWORD,
        InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
        InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
        -> true
        else -> false
    }

    /** The numbers are those of Native_start in crates/android/src/lib.rs. */
    private fun enterIcon(info: EditorInfo): Int {
        if (info.imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION != 0) return 0
        return when (info.imeOptions and EditorInfo.IME_MASK_ACTION) {
            EditorInfo.IME_ACTION_SEARCH -> 1
            EditorInfo.IME_ACTION_SEND -> 2
            EditorInfo.IME_ACTION_NEXT, EditorInfo.IME_ACTION_GO -> 3
            EditorInfo.IME_ACTION_DONE -> 4
            else -> 0
        }
    }

    private fun save() {
        Native.learned(handle)?.let { write(learned(language), it) }
    }

    private fun read(name: String): String = try {
        File(filesDir, name).readText()
    } catch (_: IOException) {
        "" // Nothing saved yet.
    }

    /** In two steps, for a crash not to leave half a file behind. */
    private fun replace(name: String, fill: (File) -> Unit) {
        val draft = File(filesDir, "$name.new")
        fill(draft)
        if (!draft.renameTo(File(filesDir, name))) throw IOException("cannot rename $draft")
    }

    private fun write(name: String, text: String) {
        try {
            replace(name) { it.writeText(text) }
        } catch (error: IOException) {
            Log.e(TAG, "Cannot save $name", error)
        }
    }

    internal companion object {
        const val TAG = "Reliboard"
        private const val SETTINGS = "settings.txt"

        private fun dictionary(language: String) = "dictionary-$language.txt"
        private fun learned(language: String) = "learned-$language.txt"

        /** To be changed if the format of the dictionaries ever does. */
        private const val DICTIONARIES =
            "https://github.com/gallifree/reliboard/releases/download/dictionaries-1"
        private const val TIMEOUT = 15_000
        private const val SEPARATOR = '\u001f'

        /** Characters to read before the cursor: at least 128 for sync. */
        private const val CONTEXT = 160
    }
}
