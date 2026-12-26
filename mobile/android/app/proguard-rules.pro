# Règles R8 propres à l'application. kotlinx.serialization, Room, WorkManager,
# OkHttp et Compose embarquent déjà les leurs.

# Numéros de ligne conservés pour relire une pile d'appels avec mapping.txt.
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# Ktor référence SLF4J de façon facultative ; aucun journal HTTP n'est émis.
-dontwarn org.slf4j.**
