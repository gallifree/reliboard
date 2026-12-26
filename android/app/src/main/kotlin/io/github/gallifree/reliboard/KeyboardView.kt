package io.github.gallifree.reliboard

import android.annotation.SuppressLint
import android.graphics.Rect
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView

/** Lends its surface to Rust, and forwards touches. Draws only when needed. */
@SuppressLint("ViewConstructor")
internal class KeyboardView(
    private val service: KeyboardService,
    private var handle: Long,
) : SurfaceView(service), SurfaceHolder.Callback {
    private val choreographer = Choreographer.getInstance()
    private val onFrame = Choreographer.FrameCallback { render() }
    private val wakeUp = Runnable { requestFrame() }
    private var requested = false
    private var ready = false

    init {
        holder.addCallback(this)
    }

    /** Another view takes over: this one must not touch the keyboard again. */
    fun release() {
        if (handle == 0L) return
        choreographer.removeFrameCallback(onFrame)
        removeCallbacks(wakeUp)
        lend(null)
        handle = 0L
    }

    fun requestFrame() {
        if (requested || !ready) return
        requested = true
        choreographer.postFrameCallback(onFrame)
    }

    private fun render() {
        requested = false
        if (handle == 0L || !ready) return
        val size = holder.surfaceFrame
        val delay = try {
            Native.frame(handle, size.width(), size.height(), seconds(SystemClock.uptimeMillis()))
        } catch (error: RuntimeException) {
            Log.e(KeyboardService.TAG, "Cannot draw the keyboard", error)
            ready = false
            return
        }
        // Holding backspace writes without any new touch.
        service.flush()
        removeCallbacks(wakeUp)
        when {
            delay == 0.0 -> requestFrame()
            delay > 0.0 -> postDelayed(wakeUp, (delay * 1000).toLong() + 1)
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val height = if (handle == 0L) 0 else Native.height(handle)
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), height)
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        // Words often start at the edge, where the system expects « back ».
        systemGestureExclusionRects = listOf(Rect(0, 0, right - left, bottom - top))
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (handle == 0L) return false
        val pointer = event.actionIndex
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                requestUnbufferedDispatch(event)
                send(event, pointer, Native.DOWN)
            }
            MotionEvent.ACTION_MOVE -> for (index in 0 until event.pointerCount) {
                for (past in 0 until event.historySize) {
                    Native.touch(
                        handle,
                        event.getPointerId(index),
                        Native.MOVE,
                        event.getHistoricalX(index, past),
                        event.getHistoricalY(index, past),
                        seconds(event.getHistoricalEventTime(past)),
                    )
                }
                send(event, index, Native.MOVE)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> send(event, pointer, Native.UP)
            MotionEvent.ACTION_CANCEL -> for (index in 0 until event.pointerCount) {
                send(event, index, Native.CANCEL)
            }
        }
        service.flush()
        requestFrame()
        return true
    }

    private fun send(event: MotionEvent, index: Int, phase: Int) {
        val finger = event.getPointerId(index)
        val time = seconds(event.eventTime)
        Native.touch(handle, finger, phase, event.getX(index), event.getY(index), time)
    }

    /** Touches and frames are dated with the same clock. */
    private fun seconds(milliseconds: Long) = milliseconds / 1000.0

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (handle != 0L) lend(holder)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        // Right now, for the keyboard not to appear empty first.
        render()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        if (handle != 0L) lend(null)
    }

    private fun lend(holder: SurfaceHolder?) {
        ready = try {
            Native.surface(handle, holder?.surface)
            holder != null
        } catch (error: RuntimeException) {
            Log.e(KeyboardService.TAG, "Cannot use the surface", error)
            false
        }
    }
}
