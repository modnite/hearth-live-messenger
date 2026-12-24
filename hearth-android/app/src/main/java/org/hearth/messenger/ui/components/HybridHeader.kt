package org.hearth.messenger.ui.components

import androidx.compose.foundation.layout.height
import androidx.compose.ui.draw.shadow
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.background
import kotlinx.coroutines.launch
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarColors
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.data.User
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.theme.Skin
import org.hearth.messenger.ui.theme.LocalAppSkin

private val Sky = Color(0xFF349CCD)
private val SkyMid = Color(0xFF8FD0EE)

@Composable
fun isDarkScheme() = MaterialTheme.colorScheme.background.luminance() < 0.3f

/** Top bar colours: the Hybrid skin lets its sky header show through; every other skin keeps the plain bar. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun skyBarColors(plain: Color = MaterialTheme.colorScheme.background): TopAppBarColors {
    val hybrid = LocalAppSkin.current.skin == Skin.Hybrid
    return if (hybrid) TopAppBarDefaults.topAppBarColors(
        containerColor = Color.Transparent, scrolledContainerColor = Color.Transparent,
        titleContentColor = Color.White, actionIconContentColor = Color.White, navigationIconContentColor = Color.White,
    ) else TopAppBarDefaults.topAppBarColors(containerColor = plain)
}

/**
 * The sky behind a tab's top bar, with the signed-in person's tile, name, status and personal message under it. Other skins get the bar
 * on its own, so nothing changes for them.
 */
@Composable
fun SkyTop(onMeClick: (() -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) {
    val hybrid = LocalAppSkin.current.skin == Skin.Hybrid
    if (!hybrid) { Column { content() }; return }
    val dark = isDarkScheme()
    val me by LocalContext.current.hearth.repo.me.collectAsState()
    val top = if (dark) listOf(Color(0xFF1B5F80), Color(0xFF123D52), Color.Transparent) else listOf(Sky, SkyMid, Color.Transparent)
    Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(top))) {
        content()
        me?.let { MeRow(it, dark, onMeClick) }
    }
}

fun statusLabel(status: String) = when (status) {
    "online" -> "Available"
    "away" -> "Away"
    "busy" -> "Busy"
    else -> "Appear offline"
}

fun statusColor(status: String) = when (status) {
    "online" -> Color(0xFF3FB53F)
    "away" -> Color(0xFFE9A31A)
    "busy" -> Color(0xFFD33333)
    else -> Color(0xFFAAAAAA)
}

@Composable
private fun MeRow(me: User, dark: Boolean, onClick: (() -> Unit)?) {
    val ink = if (dark) Color.White else Color(0xFF0E2A3B)
    Row(Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(start = 16.dp, end = 16.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        UserAvatar(me.copy(status = if (me.status == "invisible") "offline" else me.status), 52.dp, showStatus = true)
        Spacer(Modifier.width(12.dp))
        Column {
            Row(verticalAlignment = Alignment.Bottom) {
                Text(me.displayName.ifBlank { me.username }, color = ink, fontSize = 19.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                Spacer(Modifier.width(6.dp))
                Text("(" + statusLabel(me.status) + ")", color = ink.copy(alpha = 0.8f), fontSize = 12.sp, modifier = Modifier.padding(bottom = 2.dp))
            }
            if (me.statusMessage.isNotBlank()) Text(me.statusMessage, color = ink.copy(alpha = 0.85f), fontSize = 13.sp, maxLines = 1)
        }
    }
}

/** The sky gradient behind a single bar, for screens that have no signed-in-person row under it (a conversation). */
@Composable
fun SkyBar(content: @Composable () -> Unit) {
    if (LocalAppSkin.current.skin != Skin.Hybrid) { content(); return }
    val dark = isDarkScheme()
    val colors = if (dark) listOf(Color(0xFF1B5F80), Color(0xFF16506D)) else listOf(Sky, Color(0xFF5DB6DD))
    Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(colors))) { content() }
}

private val Navy = Color(0xFF1B3C5A)
private val SkyLine = Color(0xFF8FB6CC)

/**
 * The Hybrid home header, as drawn in the mockups: the sky, your tile, your name with your status (tap to change it), your personal message
 * (tap to write one), an action word on the right, and a search pill underneath.
 */
@Composable
fun HybridHead(query: String, onQuery: (String) -> Unit, placeholder: String, action: String?, title: String = "", onAction: (() -> Unit)?) {
    if (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp < 500) {
        // The list pane beside a chat on a phone held on its side: a title and the search, no room for the person's own block.
        val darkC = isDarkScheme()
        val inkC = if (darkC) Color.White else Navy
        val topC = if (darkC) listOf(Color(0xFF1B5F80), Color(0xFF14465F)) else listOf(Sky, Color(0xFFA0D8F2))
        Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(topC)).statusBarsPadding().padding(horizontal = 10.dp, vertical = 8.dp), verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, color = inkC, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                if (action != null) Text(action, color = if (darkC) Color.White else Color(0xFF355A88), fontSize = 12.sp, modifier = Modifier.clickable(enabled = onAction != null) { onAction?.invoke() })
            }
            androidx.compose.foundation.text.BasicTextField(
                value = query, onValueChange = onQuery, singleLine = true,
                textStyle = androidx.compose.ui.text.TextStyle(fontSize = 12.sp, color = Color(0xFF222222)),
                modifier = Modifier.fillMaxWidth(),
                decorationBox = { inner ->
                    Box(Modifier.fillMaxWidth().clip(androidx.compose.foundation.shape.RoundedCornerShape(14.dp)).background(Color.White).border(1.dp, SkyLine, androidx.compose.foundation.shape.RoundedCornerShape(14.dp)).padding(horizontal = 10.dp, vertical = 4.dp)) {
                        if (query.isEmpty()) Text(placeholder.substringBefore(" and "), color = Color(0xFF6D6D6D), fontSize = 12.sp); inner()
                    }
                },
            )
        }
        return
    }
    val app = LocalContext.current.hearth
    val me by app.repo.me.collectAsState()
    val dark = isDarkScheme()
    val ink = if (dark) Color.White else Navy
    val top = if (dark) listOf(Color(0xFF1B5F80), Color(0xFF14465F)) else listOf(Sky, Color(0xFFA0D8F2))
    var statusMenu by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    var editing by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(top)).statusBarsPadding().padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 10.dp), verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            me?.let { UserAvatar(it.copy(status = if (it.status == "invisible") "offline" else it.status), 50.dp, showStatus = true) }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.Bottom) {
                    Text(me?.displayName?.ifBlank { me?.username } ?: "", color = ink, fontSize = 19.sp, maxLines = 1)
                    Spacer(Modifier.width(6.dp))
                    androidx.compose.foundation.layout.Box {
                        Text("(" + statusLabel(me?.status ?: "online") + ") ▾", color = ink, fontSize = 12.sp, modifier = Modifier.clickable { statusMenu = true }.padding(bottom = 2.dp))
                        androidx.compose.material3.DropdownMenu(expanded = statusMenu, onDismissRequest = { statusMenu = false }) {
                            for ((key, label) in listOf("online" to "Available", "busy" to "Busy", "away" to "Away", "invisible" to "Appear offline")) {
                                androidx.compose.material3.DropdownMenuItem(
                                    leadingIcon = { androidx.compose.foundation.layout.Box(Modifier.size(12.dp).background(if (key == "invisible") statusColor("offline") else statusColor(key))) },
                                    text = { Text(label) },
                                    onClick = { statusMenu = false; app.repo.setMyStatus(key, me?.statusMessage ?: "") },
                                )
                            }
                        }
                    }
                }
                Text(
                    (me?.statusMessage?.ifBlank { null } ?: "Share what is on your mind") + " ▾", color = ink, fontSize = 12.5.sp, maxLines = 1,
                    modifier = Modifier.clickable { editing = true },
                )
            }
            if (action != null) Text(action, color = if (dark) Color.White else Color(0xFF355A88), fontSize = 12.sp, modifier = Modifier.clickable(enabled = onAction != null) { onAction?.invoke() }.padding(8.dp))
        }
        androidx.compose.foundation.text.BasicTextField(
            value = query, onValueChange = onQuery, singleLine = true,
            textStyle = androidx.compose.ui.text.TextStyle(fontSize = 13.sp, color = Color(0xFF222222)),
            modifier = Modifier.fillMaxWidth(),
            decorationBox = { inner ->
                Box(
                    Modifier.fillMaxWidth().clip(androidx.compose.foundation.shape.RoundedCornerShape(16.dp)).background(Color.White)
                        .border(1.dp, SkyLine, androidx.compose.foundation.shape.RoundedCornerShape(16.dp)).padding(horizontal = 14.dp, vertical = 8.dp),
                ) { if (query.isEmpty()) Text(placeholder, color = Color(0xFF6D6D6D), fontSize = 13.sp); inner() }
            },
        )
    }
    if (editing) {
        var text by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(me?.statusMessage ?: "") }
        val scope = androidx.compose.runtime.rememberCoroutineScope()
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { editing = false },
            title = { Text("Personal message") },
            text = { androidx.compose.material3.OutlinedTextField(value = text, onValueChange = { text = it.take(160) }, singleLine = true, supportingText = { Text("${text.length} of 160") }) },
            confirmButton = { androidx.compose.material3.TextButton(onClick = { editing = false; scope.launch { runCatching { app.repo.updateProfile(null, text) } } }) { Text("Save") } },
            dismissButton = { androidx.compose.material3.TextButton(onClick = { editing = false }) { Text("Cancel") } },
        )
    }
}

/** The yellow strip under the header: connection state, or a count of waiting requests. */
@Composable
fun HybridBanner(text: String, link: String? = null, onLink: (() -> Unit)? = null) {
    if (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp < 500) return
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 2.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(8.dp)).background(Color(0xFFFFFBC6))
            .border(1.dp, Color(0xFFE8D88A), androidx.compose.foundation.shape.RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 6.dp),
    ) {
        Text(text, color = Color(0xFF3A3A3A), fontSize = 12.5.sp)
        if (link != null) { Spacer(Modifier.width(6.dp)); Text(link, color = Color(0xFF0066CC), fontSize = 12.5.sp, modifier = Modifier.clickable { onLink?.invoke() }) }
    }
}

/** The top of the Settings tab as drawn: the signed-in person's tile, name and handle with their status, and an Edit profile button. */
@Composable
fun SettingsHead(onEdit: () -> Unit) {
    val app = androidx.compose.ui.platform.LocalContext.current.hearth
    val me by app.repo.me.collectAsState()
    val dark = isDarkScheme()
    val colors = if (dark) listOf(Color(0xFF1B5F80), Color(0xFF16506D)) else listOf(Color(0xFF349CCD), Color(0xFFA0D8F2))
    val ink = if (dark) Color.White else Color(0xFF0E2A3B)
    Row(
        Modifier.fillMaxWidth().background(Brush.verticalGradient(colors)).statusBarsPadding().padding(horizontal = 16.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        me?.let { u ->
            UserAvatar(u.copy(status = if (u.status == "invisible") "offline" else u.status), 60.dp, showStatus = true)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(u.displayName.ifBlank { u.username }, color = ink, fontSize = 20.sp, maxLines = 1)
                Text("@" + u.username + " \u00B7 " + statusLabel(u.status) + " \u25BE", color = ink.copy(alpha = 0.85f), fontSize = 12.5.sp, maxLines = 1)
            }
            Box(Modifier.clip(RoundedCornerShape(4.dp)).background(Color(0xFFF4FAFE)).border(1.dp, Color(0xFF8FB6CC), RoundedCornerShape(4.dp)).clickable(onClick = onEdit).padding(horizontal = 12.dp, vertical = 6.dp)) {
                Text("Edit profile", color = Color(0xFF1B3C5A), fontSize = 13.sp)
            }
        }
    }
}

/** The bottom bar as drawn: the tabs written out, no icons, the open one in a pale pill; a number after a tab that has something waiting. */
@Composable
fun HybridTabBar(labels: List<String>, selected: Int, counts: List<Int>, compact: Boolean, onSelect: (Int) -> Unit) {
    val dark = isDarkScheme()
    val wash = if (dark) listOf(Color(0xFF1B2A34), Color(0xFF14202A)) else listOf(Color.White, Color(0xFFDBEEF7))
    Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(wash))) {
        androidx.compose.foundation.layout.Box(Modifier.fillMaxWidth().height(1.dp).background(if (dark) Color(0xFF2B4252) else Color(0xFFCFE3EF)))
        Row(
            Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 8.dp, vertical = if (compact) 4.dp else 10.dp),
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.SpaceAround,
        ) {
            labels.forEachIndexed { i, label ->
                val on = i == selected
                Text(
                    label + if ((counts.getOrNull(i) ?: 0) > 0) " " + counts[i] else "", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold,
                    color = if (on) Color(0xFF0A4A6B) else if (dark) Color(0xFFB9DDF0) else Color(0xFF355A88),
                    modifier = Modifier.clip(androidx.compose.foundation.shape.RoundedCornerShape(12.dp)).background(if (on) Color(0xFFBFE4F5) else Color.Transparent)
                        .clickable { onSelect(i) }.padding(horizontal = 14.dp, vertical = 4.dp),
                )
            }
        }
    }
}

/** The new-chat button as drawn: a rounded square with a blue wash and a plus. */
@Composable
fun HybridFab(onClick: () -> Unit) {
    Box(
        Modifier.size(56.dp).shadow(6.dp, androidx.compose.foundation.shape.RoundedCornerShape(18.dp)).clip(androidx.compose.foundation.shape.RoundedCornerShape(18.dp))
            .background(Brush.verticalGradient(listOf(Color(0xFF49A9D6), Color(0xFF2F93C4)))).clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Text("+", color = Color.White, fontSize = 28.sp) }
}
