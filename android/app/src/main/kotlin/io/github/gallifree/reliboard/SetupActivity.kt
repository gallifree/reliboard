package io.github.gallifree.reliboard

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

/** Android wants keyboards to be turned on by hand: this shows where. */
class SetupActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val margin = (24 * resources.displayMetrics.density).toInt()
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setOnApplyWindowInsetsListener { v, insets ->
                val bars = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.ime(),
                )
                v.setPadding(
                    margin + bars.left, margin + bars.top, margin + bars.right, margin + bars.bottom,
                )
                insets
            }
        }
        fun add(view: View) = column.addView(
            view,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { bottomMargin = margin / 2 },
        )
        add(TextView(this).apply {
            setText(R.string.setup_intro)
            textSize = 18f
        })
        add(Button(this).apply {
            setText(R.string.setup_enable)
            setOnClickListener { startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS)) }
        })
        add(Button(this).apply {
            setText(R.string.setup_choose)
            setOnClickListener {
                getSystemService(InputMethodManager::class.java).showInputMethodPicker()
            }
        })
        add(EditText(this).apply {
            setHint(R.string.setup_try)
            minLines = 3
        })
        setContentView(column)
    }
}
