package com.projectgraphite.slate

import com.projectgraphite.slate.ui.Piece
import com.projectgraphite.slate.ui.Run
import com.projectgraphite.slate.ui.pieces
import com.projectgraphite.slate.ui.plain
import com.projectgraphite.slate.ui.runs
import org.junit.Assert.assertEquals
import org.junit.Test

class MarkdownTest {
    @Test
    fun `an answer is split into what it is made of`() {
        val answer = """
            Amr,

            the fix is in.
            It works.

            ## What changed ##
            - **Dock:** it floats
              and it glows
                - nested
            - [x] done

              More on that.
            1. first
            2) second

            ```kotlin
            val a = "**b**"

            # not a title
            ```
            > quoted
            > - with a point

            | Name | Count |
            |:-----|------:|
            | a \| b | 3 |
            | alone |
            ---
            End
        """.trimIndent()
        assertEquals(
            listOf(
                Piece.Words("Amr,"),
                Piece.Words("the fix is in.\nIt works."),
                Piece.Words("What changed", 2),
                Piece.Point("•", "**Dock:** it floats\nand it glows"),
                Piece.Point("•", "nested", 1),
                Piece.Point("✓", "done"),
                Piece.Point("", "More on that."),
                Piece.Point("1.", "first"),
                Piece.Point("2)", "second"),
                Piece.Code("val a = \"**b**\"\n\n# not a title"),
                Piece.Quote(listOf(Piece.Words("quoted"), Piece.Point("•", "with a point"))),
                Piece.Grid(listOf(listOf("Name", "Count"), listOf("a | b", "3"), listOf("alone", ""))),
                Piece.Divide,
                Piece.Words("End"),
            ),
            pieces(answer),
        )
    }

    @Test
    fun `code that was never closed and code inside a point keep their lines`() {
        assertEquals(listOf(Piece.Code("a\n  b")), pieces("```\na\n  b"))
        assertEquals(listOf(Piece.Point("•", "run"), Piece.Code("cargo test\n  -j 4"), Piece.Point("•", "then")), pieces("- run\n  ```\n  cargo test\n    -j 4\n  ```\n- then"))
    }

    @Test
    fun `marks inside a line become looks`() {
        assertEquals(
            listOf(Run("a "), Run("bold ", bold = true), Run("and leaning", bold = true, leaning = true), Run(" "), Run("x*y*z", code = true), Run(" "), Run("gone", struck = true)),
            runs("a **bold *and leaning*** `x*y*z` ~~gone~~"),
        )
        assertEquals(
            listOf(Run("see "), Run("the docs", link = "https://a.b/c_(d)"), Run(", "), Run("https://a.b/c", link = "https://a.b/c"), Run(". And "), Run("Dock.kt", code = true, link = "ui/Dock.kt")),
            runs("see [the docs](https://a.b/c_(d)), https://a.b/c. And [`Dock.kt`](ui/Dock.kt)"),
        )
    }

    @Test
    fun `names, sums and paths stay as they are`() {
        for (text in listOf("my_file_name.rs and _private", "2 * 3 * 4", "a ** b", "*.kt and *.rs", "C:\\STUFF\\Slate", "[x] and (y)", "5 ~~ 6", "")) assertEquals(text, runs(text).joinToString("") { it.text })
        assertEquals(listOf(Run("snake_case_name")), runs("snake_case_name"))
        assertEquals("*not leaning*", runs("\\*not leaning\\*").joinToString("") { it.text })
    }

    @Test
    fun `a preview shows no marks`() {
        assertEquals("Done\nit works, see the log\nName  Count\na  3", plain("## Done\n- **it** works, see [the log](x.log)\n\n|Name|Count|\n|-|-|\n|`a`|3|"))
    }
}
