package rdc.saasetablissement.app.domain.modele

import java.math.BigDecimal
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/** Décimal exact : l'API l'envoie en chaîne (« 16.50 »), un nombre est aussi accepté. */
object SerialiseurDecimal : KSerializer<BigDecimal> {
    override val descriptor: SerialDescriptor =
        PrimitiveSerialDescriptor("Decimal", PrimitiveKind.STRING)

    override fun deserialize(decoder: Decoder): BigDecimal {
        val texte = ((decoder as JsonDecoder).decodeJsonElement() as? JsonPrimitive)?.contentOrNull
        return texte?.toBigDecimalOrNull() ?: throw SerializationException("Décimal attendu")
    }

    override fun serialize(encoder: Encoder, value: BigDecimal) =
        encoder.encodeString(value.toPlainString())
}

/** Libellé donné directement ou porté par un objet de référence (`display_name`, `name`…). */
object SerialiseurLibelle : KSerializer<String> {
    override val descriptor: SerialDescriptor =
        PrimitiveSerialDescriptor("Libelle", PrimitiveKind.STRING)

    override fun deserialize(decoder: Decoder): String =
        when (val element = (decoder as JsonDecoder).decodeJsonElement()) {
            is JsonPrimitive -> element.contentOrNull.orEmpty()
            is JsonObject -> CLES.firstNotNullOfOrNull {
                (element[it] as? JsonPrimitive)?.contentOrNull
            }.orEmpty()
            else -> ""
        }

    override fun serialize(encoder: Encoder, value: String) = encoder.encodeString(value)

    private val CLES = listOf("display_name", "name", "label", "title", "code")
}
