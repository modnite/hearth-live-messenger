package org.hearth.messenger.call

import android.content.Context
import org.tensorflow.lite.Interpreter
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** [PersonFinder] with Google's selfie segmentation model (assets/person.tflite, see person-licence.txt), run on the phone itself. */
class LitePersonFinder(context: Context) : PersonFinder {
    private fun direct(bytes: Int) = ByteBuffer.allocateDirect(bytes).order(ByteOrder.nativeOrder())
    private val cells = PersonFinder.SIZE * PersonFinder.SIZE
    private val input = direct(cells * 3 * 4)
    private val output = direct(cells * 4)
    private val runner = Interpreter(
        context.assets.open("person.tflite").use { it.readBytes() }.let { b -> direct(b.size).apply { put(b); rewind() } },
        Interpreter.Options().setNumThreads(2),
    )

    override fun find(rgb: FloatArray, mask: FloatArray) {
        input.rewind(); output.rewind()
        input.asFloatBuffer().put(rgb)
        runner.run(input, output)
        output.rewind()
        output.asFloatBuffer().get(mask)
    }

    override fun close() = runner.close()
}
