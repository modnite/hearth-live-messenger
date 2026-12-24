package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.home.Picture

@Immutable
data class PickContact(val id: String, val name: String, val status: String, val picture: Picture, val online: Boolean, val checked: Boolean)

@Immutable
data class NewGroupDraft(val name: String, val topic: String, val encrypted: Boolean)

/** New chat / new group: pick contacts, and once two or more are ticked the group details apply. */
@Composable
fun NewChatView(
    contacts: List<PickContact>, search: String, draft: NewGroupDraft,
    onBack: () -> Unit, onSearch: (String) -> Unit, onToggle: (PickContact) -> Unit, onDraft: (NewGroupDraft) -> Unit,
    onFindByUsername: () -> Unit, onFriendCode: () -> Unit, onCreate: () -> Unit, modifier: Modifier = Modifier, title: String = "New chat",
    createLabel: String = "Create group", createEnabled: Boolean = true, showGroup: Boolean = true, showEncrypted: Boolean = true, error: String? = null,
) {
    Column(modifier.fillMaxSize().background(H.Surface)) {
        TitleBar(title, onBack)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            Box(Modifier.padding(horizontal = 14.dp, vertical = 10.dp)) { HearthField(search, onSearch, "Search your contacts") }
            contacts.forEach { c ->
                PersonRow(c.name, c.status, c.picture, c.online, onClick = { onToggle(c) }) { HearthCheck(c.checked) }
            }
            if (showGroup) HearthCard(Modifier.padding(horizontal = 14.dp, vertical = 10.dp)) {
                Text("Group details", style = H.bold.copy(color = H.Section))
                HearthField(draft.name, { onDraft(draft.copy(name = it)) }, "Group name")
                HearthField(draft.topic, { onDraft(draft.copy(topic = it)) }, "Topic (optional)")
                if (showEncrypted) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    HearthSwitch(draft.encrypted, { onDraft(draft.copy(encrypted = it)) })
                    Text("End-to-end encrypted", style = H.bold)
                }
            }
            HearthCard(Modifier.padding(horizontal = 14.dp)) {
                Text("Not a contact yet?", style = H.bold.copy(color = H.Section))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillButton("Find by username", ButtonKind.Primary, onClick = onFindByUsername)
                    PillButton("Friend code", onClick = onFriendCode)
                }
            }
        }
        if (error != null) Text(error, style = H.small.copy(color = H.Danger), modifier = Modifier.padding(horizontal = 14.dp))
        PillButton(
            createLabel, ButtonKind.Primary, Modifier.navigationBarsPadding().padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 22.dp)
                .fillMaxWidth().heightIn(min = 44.dp), enabled = createEnabled, onClick = onCreate,
        )
    }
}
