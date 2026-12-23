package com.projectgraphite.slate.sense

private const val DARK = 2f

class LightSigns(sensitivity: Int, private val tell: (String) -> Unit) {
    var usual: Float? = null
        private set
    var dark = false
        private set
    private val depth = (0.65f / strictness(sensitivity).coerceIn(0.75f, 1.6f)).coerceAtMost(0.85f)
    private var last = 0L
    private var dip = 0L
    private var rise = 0L
    private var darkSince = 0L
    private var waiting: Pair<Long, String>? = null

    fun touched() {
        waiting = null
        dip = 0
    }

    fun see(at: Long, lux: Float) {
        val normal = usual ?: lux
        val step = ((at - last).coerceIn(0, 1_000) / 5_000f).takeIf { last != 0L } ?: 0f
        last = at
        waiting?.takeIf { at >= it.first }?.let {
            waiting = null
            tell(it.second)
        }
        if (lux < DARK) {
            if (darkSince == 0L) darkSince = at
            dark = dark || at - darkSince > 3_000
        } else if (lux > DARK * 2) {
            darkSince = 0
            dark = false
        }
        when {
            normal >= 4 && lux < normal * depth -> {
                rise = 0
                if (dip == 0L) dip = at
                if (at - dip < 5_000) return
                if (lux < normal * 0.3f) tell("lights off")
                dip = 0
                usual = lux
            }
            lux > normal * 2.5f + 5 -> {
                dip = 0
                if (rise == 0L) rise = at
                if (at - rise < 2_000) return
                tell("lights on")
                rise = 0
                usual = lux
            }
            else -> {
                rise = 0
                if (dip != 0L) {
                    val length = at - dip
                    when {
                        length <= 700 -> waiting = at + 500 to "wave"
                        length >= 1_000 -> waiting = at + 500 to "hover"
                    }
                    dip = 0
                }
                usual = normal + (lux - normal) * step
            }
        }
    }
}
