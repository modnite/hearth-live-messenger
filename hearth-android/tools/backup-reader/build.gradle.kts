import org.jetbrains.compose.desktop.application.dsl.TargetFormat

plugins {
    kotlin("jvm") version "2.0.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.0.21"
    id("org.jetbrains.compose") version "1.7.0"
}

group = "org.hearth.messenger"
version = "1.2.0"

dependencies {
    implementation(compose.desktop.currentOs)
    implementation(compose.material3)
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")
    implementation("org.bouncycastle:bcprov-jdk18on:1.78.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-swing:1.9.0")
    testImplementation(kotlin("test"))
}

kotlin { jvmToolchain(17) }

tasks.test { useJUnit() }

compose.desktop {
    application {
        mainClass = "org.hearth.messenger.reader.MainKt"
        nativeDistributions {
            targetFormats(TargetFormat.Msi, TargetFormat.Dmg, TargetFormat.Deb)
            packageName = "Hearth Live Messenger Backup Reader"
            packageVersion = "1.2.0"
            description = "Opens Hearth Live Messenger backups on a computer. Only the account that made a backup can open it."
            vendor = "Hearth"
            windows { menuGroup = "Hearth Live Messenger"; shortcut = true }
        }
    }
}
