package rdc.saasetablissement.app.domain

/**
 * Code QR d'un texte court (ISO/IEC 18004), en octets, correction M. Un seul écran s'en sert, celui
 * du second facteur : ces règles tiennent ici, sans bibliothèque de plus dans l'application.
 */
class CodeQr private constructor(val taille: Int) {
    private val noirs = Array(taille) { BooleanArray(taille) }

    /** Repères, synchronisation, format et version : le masque ne les touche pas. */
    private val reserves = Array(taille) { BooleanArray(taille) }

    fun noir(x: Int, y: Int): Boolean = noirs[y][x]

    private fun poser(x: Int, y: Int, noir: Boolean) {
        noirs[y][x] = noir
        reserves[y][x] = true
    }

    private fun dessinerReperes(version: Int) {
        for (i in 0 until taille) {
            poser(6, i, i % 2 == 0)
            poser(i, 6, i % 2 == 0)
        }
        for ((cx, cy) in listOf(3 to 3, taille - 4 to 3, 3 to taille - 4)) dessinerCarre(cx, cy, 4)
        val centres = alignements(version)
        for ((i, x) in centres.withIndex()) {
            for ((j, y) in centres.withIndex()) {
                val surUnRepere = (i == 0 && j == 0) || (i == 0 && j == centres.lastIndex) || (i == centres.lastIndex && j == 0)
                if (!surUnRepere) dessinerCarre(x, y, 2)
            }
        }
        if (version >= 7) dessinerVersion(version)
    }

    /** Carrés emboîtés : [rayon] 4 pour un coin, marge blanche comprise, 2 pour un alignement. */
    private fun dessinerCarre(cx: Int, cy: Int, rayon: Int) {
        for (dy in -rayon..rayon) {
            for (dx in -rayon..rayon) {
                val (x, y) = cx + dx to cy + dy
                val distance = maxOf(kotlin.math.abs(dx), kotlin.math.abs(dy))
                val noir = if (rayon == 4) distance != 2 && distance != 4 else distance != 1
                if (x in 0 until taille && y in 0 until taille) poser(x, y, noir)
            }
        }
    }

    private fun dessinerVersion(version: Int) {
        var reste = version
        repeat(12) { reste = (reste shl 1) xor ((reste ushr 11) * 0x1F25) }
        val bits = (version shl 12) or reste
        for (i in 0 until 18) {
            val (a, b) = taille - 11 + i % 3 to i / 3
            poser(a, b, bit(bits, i))
            poser(b, a, bit(bits, i))
        }
    }

    /** Niveau de correction (M vaut 0) et masque, écrits deux fois autour des coins. */
    private fun dessinerFormat(masque: Int) {
        var reste = masque
        repeat(10) { reste = (reste shl 1) xor ((reste ushr 9) * 0x537) }
        val bits = ((masque shl 10) or reste) xor 0x5412
        for (i in 0..5) poser(8, i, bit(bits, i))
        poser(8, 7, bit(bits, 6))
        poser(8, 8, bit(bits, 7))
        poser(7, 8, bit(bits, 8))
        for (i in 9..14) poser(14 - i, 8, bit(bits, i))
        for (i in 0..7) poser(taille - 1 - i, 8, bit(bits, i))
        for (i in 8..14) poser(8, taille - 15 + i, bit(bits, i))
        poser(8, taille - 8, true)
    }

    /** Deux colonnes à la fois, de droite à gauche, en montant puis en descendant. */
    private fun ecrire(donnees: ByteArray) {
        var i = 0
        var droite = taille - 1
        while (droite >= 1) {
            if (droite == 6) droite = 5
            val monte = (droite + 1) and 2 == 0
            for (pas in 0 until taille) {
                for (x in listOf(droite, droite - 1)) {
                    val y = if (monte) taille - 1 - pas else pas
                    if (reserves[y][x] || i >= donnees.size * 8) continue
                    noirs[y][x] = bit(donnees[i ushr 3].toInt(), 7 - (i and 7))
                    i++
                }
            }
            droite -= 2
        }
    }

    private fun masquer(masque: Int) {
        for (y in 0 until taille) {
            for (x in 0 until taille) {
                val inverse = when (masque) {
                    0 -> (x + y) % 2 == 0
                    1 -> y % 2 == 0
                    2 -> x % 3 == 0
                    3 -> (x + y) % 3 == 0
                    4 -> (x / 3 + y / 2) % 2 == 0
                    5 -> x * y % 2 + x * y % 3 == 0
                    6 -> (x * y % 2 + x * y % 3) % 2 == 0
                    else -> ((x + y) % 2 + x * y % 3) % 2 == 0
                }
                if (inverse && !reserves[y][x]) noirs[y][x] = !noirs[y][x]
            }
        }
    }

    /** Ce qui gênerait la lecture : longues lignes, pavés, faux repères, déséquilibre. */
    private fun penalite(): Int {
        var total = 0
        val lignes = noirs.map { ligne -> ligne.joinToString("") { if (it) "1" else "0" } }
        val colonnes = (0 until taille).map { x -> lignes.joinToString("") { it[x].toString() } }
        for (ligne in lignes + colonnes) {
            total += SUITES.findAll(ligne).sumOf { it.value.length - 2 }
            for (faux in FAUX_REPERES) total += 40 * ligne.windowed(faux.length).count { it == faux }
        }
        for (y in 0 until taille - 1) {
            for (x in 0 until taille - 1) {
                val couleur = noirs[y][x]
                if (couleur == noirs[y][x + 1] && couleur == noirs[y + 1][x] && couleur == noirs[y + 1][x + 1]) total += 3
            }
        }
        val part = noirs.sumOf { ligne -> ligne.count { it } } * 100 / (taille * taille)
        return total + kotlin.math.abs(part - 50) / 5 * 10
    }

    companion object {
        private val CORRECTION = intArrayOf(10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24)
        private val BLOCS = intArrayOf(1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10)
        private val SUITES = Regex("0{5,}|1{5,}")
        private val FAUX_REPERES = listOf("10111010000", "00001011101")

        /** Nul si le texte dépasse 412 octets : au-delà, le code serait trop fin pour un écran de téléphone. */
        fun de(texte: String): CodeQr? = (0..7).map { dessiner(texte, it) ?: return null }.minBy { it.penalite() }

        internal fun dessiner(texte: String, masque: Int): CodeQr? {
            val octets = texte.toByteArray()
            val version = (1..CORRECTION.size).firstOrNull { octets.size * 8 + enTete(it) <= capacite(it) * 8 } ?: return null
            return CodeQr(version * 4 + 17).apply {
                dessinerReperes(version)
                dessinerFormat(masque)
                ecrire(avecCorrection(donnees(octets, version), version))
                masquer(masque)
            }
        }

        /** Mode « octets » et longueur du texte. */
        private fun enTete(version: Int) = 4 + if (version < 10) 8 else 16

        private fun modules(version: Int): Int {
            var total = (16 * version + 128) * version + 64
            if (version >= 2) {
                val n = version / 7 + 2
                total -= (25 * n - 10) * n - 55
                if (version >= 7) total -= 36
            }
            return total
        }

        private fun capacite(version: Int) = modules(version) / 8 - CORRECTION[version - 1] * BLOCS[version - 1]

        private fun alignements(version: Int): List<Int> {
            if (version == 1) return emptyList()
            val n = version / 7 + 2
            val pas = (version * 4 + n * 2 + 1) / (n * 2 - 2) * 2
            val dernier = version * 4 + 10
            return listOf(6) + (n - 2 downTo 0).map { dernier - it * pas }
        }

        private fun donnees(octets: ByteArray, version: Int): ByteArray {
            val bits = StringBuilder("0100")
            fun ajouter(valeur: Int, longueur: Int) {
                for (i in longueur - 1 downTo 0) bits.append(if (bit(valeur, i)) '1' else '0')
            }
            ajouter(octets.size, enTete(version) - 4)
            octets.forEach { ajouter(it.toInt() and 0xFF, 8) }
            val place = capacite(version)
            repeat(minOf(4, place * 8 - bits.length)) { bits.append('0') }
            while (bits.length % 8 != 0) bits.append('0')
            val pleins = bits.chunked(8).map { it.toInt(2).toByte() }
            return ByteArray(place) { i ->
                pleins.getOrNull(i) ?: (if ((i - pleins.size) % 2 == 0) 0xEC else 0x11).toByte()
            }
        }

        /** Reed-Solomon par bloc, puis blocs entrelacés : une tache n'abîme qu'un peu de chacun. */
        private fun avecCorrection(donnees: ByteArray, version: Int): ByteArray {
            val nombre = BLOCS[version - 1]
            val correction = CORRECTION[version - 1]
            val total = modules(version) / 8
            val courts = nombre - total % nombre
            val court = total / nombre - correction
            val diviseur = diviseur(correction)
            var debut = 0
            val blocs = (0 until nombre).map { i ->
                val longueur = court + if (i < courts) 0 else 1
                donnees.copyOfRange(debut, debut + longueur).also { debut += longueur }
            }
            val corrections = blocs.map { reste(it, diviseur) }
            val sortie = ArrayList<Byte>(total)
            for (i in 0..court) blocs.forEach { bloc -> bloc.getOrNull(i)?.let(sortie::add) }
            for (i in 0 until correction) corrections.forEach { sortie += it[i] }
            return sortie.toByteArray()
        }

        private fun diviseur(degre: Int): IntArray {
            val resultat = IntArray(degre).also { it[degre - 1] = 1 }
            var racine = 1
            repeat(degre) {
                for (j in resultat.indices) {
                    resultat[j] = multiplier(resultat[j], racine)
                    if (j + 1 < degre) resultat[j] = resultat[j] xor resultat[j + 1]
                }
                racine = multiplier(racine, 2)
            }
            return resultat
        }

        private fun reste(donnees: ByteArray, diviseur: IntArray): ByteArray {
            val resultat = IntArray(diviseur.size)
            for (octet in donnees) {
                val facteur = (octet.toInt() and 0xFF) xor resultat[0]
                resultat.copyInto(resultat, 0, 1)
                resultat[resultat.lastIndex] = 0
                for (i in diviseur.indices) resultat[i] = resultat[i] xor multiplier(diviseur[i], facteur)
            }
            return ByteArray(resultat.size) { resultat[it].toByte() }
        }

        /** Produit dans le corps à 256 éléments du code QR. */
        private fun multiplier(a: Int, b: Int): Int {
            var produit = 0
            for (i in 7 downTo 0) {
                produit = (produit shl 1) xor ((produit ushr 7) * 0x11D)
                if (bit(b, i)) produit = produit xor a
            }
            return produit
        }

        private fun bit(valeur: Int, rang: Int): Boolean = (valeur ushr rang) and 1 != 0
    }
}
