# Release shrinking: R8 removes unused code (most of the extended icon set, unused library parts) and resources.
# Names are kept (no obfuscation) so crash traces from phones stay readable and nothing found by name breaks.
-dontobfuscate

# Found by name at run time.
-keep class com.jcraft.jsch.** { *; }             # SFTP: ciphers, key exchange and MACs are loaded by class name
-keep class org.apache.commons.net.** { *; }      # FTP: parsers picked by name
-keep class org.hearth.messenger.** { *; }            # the app itself is small; keep it whole (workers, receivers, serializers)

# Optional parts these libraries mention but this app never uses.
-dontwarn org.bouncycastle.**
-dontwarn com.jcraft.jsch.**
-dontwarn org.apache.commons.net.**
-dontwarn org.slf4j.**
-dontwarn org.apache.logging.log4j.**
-dontwarn org.ietf.jgss.**
-dontwarn javax.naming.**
-dontwarn com.sun.jna.**
-dontwarn org.newsclub.net.unix.**
-dontwarn com.google.errorprone.annotations.**
-dontwarn javax.annotation.**
-dontwarn org.conscrypt.**
-dontwarn org.openjsse.**
