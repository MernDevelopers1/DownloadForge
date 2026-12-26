package com.downloadforge.app.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import com.downloadforge.app.R
import com.downloadforge.app.ui.model.Block
import com.downloadforge.app.ui.model.Cell
import com.downloadforge.app.ui.theme.DfCapsStyle
import com.downloadforge.app.ui.theme.DfCardShape
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.DfDarkColours
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

/** The icons of the Mob* boards, from their own SVG paths (24 x 24). */
object DfIcons {
    private fun icon(name: String, d: String, stroke: Boolean, width: Float = 2f): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            // The paint is replaced by Icon's tint; any opaque token works here.
            val paint = SolidColor(DfDarkColours.text)
            if (stroke) {
                addPath(addPathNodes(d), stroke = paint, strokeLineWidth = width,
                    strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
            } else {
                addPath(addPathNodes(d), fill = paint)
            }
        }.build()

    val Download = icon("download", "M12 4v11M7 11l5 5 5-5M5 20h14", stroke = true)
    val Chat = icon("chat", "M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-8l-5 3v-3H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2M8 9h8M8 13h5", stroke = true)
    val Home = icon("home", "M3 11l9-8 9 8M5 9v11h5v-6h4v6h5V9", stroke = true)
    val Browser = icon("browser", "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M3 12h18M12 3C6 9 6 15 12 21C18 15 18 9 12 3", stroke = true)
    val Forward = icon("forward", "M9 6l6 6-6 6", stroke = true)
    val Queues = icon("queues", "M4 7h16M4 12h16M4 17h10", stroke = true)
    val Settings = icon("settings", "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2v3M12 19v3M2 12h3M19 12h3", stroke = true)
    val Search = icon("search", "M18 11a7 7 0 1 1-14 0a7 7 0 1 1 14 0zM20 20l-4-4", stroke = true)
    val Plus = icon("plus", "M12 5v14M5 12h14", stroke = true, width = 2.6f)
    val Minus = icon("minus", "M5 12h14", stroke = true, width = 2.6f)
    val Pause = icon("pause", "M7 5h4v14H7zM13 5h4v14h-4z", stroke = false)
    val Play = icon("play", "M8 5l11 7-11 7z", stroke = false)
    val Done = icon("done", "M5 12l4 4 10-10", stroke = true, width = 2.4f)
    val Back = icon("back", "M15 18l-6-6 6-6", stroke = true)
    val Close = icon("close", "M6 6l12 12M18 6L6 18", stroke = true)
    val Bell = icon("bell", "M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 20a2 2 0 0 0 4 0", stroke = true)
    val Retry = icon("retry", "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7", stroke = true)

    // Multi-select on the Downloads list.
    val SelectAll = icon("select-all", "M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM8 12l3 3 5-6", stroke = true)
    val Trash = icon("trash", "M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13M10 11v5M14 11v5", stroke = true)

    // Accounts screen.
    val Shield = icon("shield", "M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6zM8.5 12l2.5 2.5 4.5-5", stroke = true)
    val Lock = icon("lock", "M8 11V8a4 4 0 0 1 8 0v3M6 11h12v9H6z", stroke = true)
    val Chevron = icon("chevron", "M9 6l6 6-6 6", stroke = true)
    val More = icon("more", "M12 5h.01M12 12h.01M12 19h.01", stroke = true, width = 3f)

    // Sign-in site glyphs: plain shapes on the brand-coloured tiles, not the sites' logos.
    val Camera = icon("camera", "M8 3.5h8a4.5 4.5 0 0 1 4.5 4.5v8a4.5 4.5 0 0 1-4.5 4.5H8A4.5 4.5 0 0 1 3.5 16V8A4.5 4.5 0 0 1 8 3.5zM15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0zM17 7h.01", stroke = true)
    val Note = icon("note", "M14 3.5v11a3.5 3.5 0 1 1-3.5-3.5M14 3.5c.6 2.6 2.4 4.4 5 5", stroke = true, width = 2.4f)
}

@Composable
fun DfLogo(size: Dp, modifier: Modifier = Modifier) {
    Image(
        painter = painterResource(R.drawable.df_logo),
        contentDescription = null,
        modifier = modifier.size(size).clip(RoundedCornerShape(size / 3))
    )
}

/** The file-type badge ("MP4", "ZIP"): mono, warning text on raised (contrast pair checked). */
@Composable
fun ExtBadge(ext: String, size: Dp = 40.dp, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Box(
        modifier = modifier.size(size).clip(DfControlShape).background(c.raised).testTag("ext-badge"),
        contentAlignment = Alignment.Center
    ) {
        Text(ext, fontFamily = DfMono, fontWeight = FontWeight.Medium, fontSize = if (ext.length > 3) 10.sp else 11.sp, color = c.warningText)
    }
}

/** Board "MobDownloads": 16 blocks, done = primary, the active edge = secondary, empty = border. */
@Composable
fun SegmentBar(blocks: List<Block>, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Row(modifier = modifier.fillMaxWidth().height(6.dp).testTag("segment-bar"), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        for (b in blocks) {
            Box(
                Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(3.dp)).background(
                    when (b) {
                        Block.DONE -> c.primary
                        Block.ACTIVE -> c.secondary
                        Block.EMPTY -> c.border
                    }
                )
            )
        }
    }
}

/** Board "MobDetail": one block per connection, filled from the bottom; 8 per row. */
@Composable
fun ConnectionGrid(cells: List<Cell>, modifier: Modifier = Modifier, perRow: Int = 8, cellHeight: Dp = 36.dp) {
    val c = LocalDfColours.current
    Column(modifier = modifier.fillMaxWidth().testTag("connection-grid"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (row in cells.chunked(perRow)) {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                for (cell in row) {
                    Box(
                        Modifier.weight(1f).height(cellHeight).clip(RoundedCornerShape(4.dp)).background(c.raised),
                        contentAlignment = Alignment.BottomCenter
                    ) {
                        if (cell.fill > 0f) {
                            Box(
                                Modifier.fillMaxWidth().fillMaxHeight(cell.fill)
                                    .background(if (cell.done) c.primary else c.secondary)
                            )
                        }
                    }
                }
                repeat(perRow - row.size) { Box(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
fun CapsLabel(text: String, modifier: Modifier = Modifier, color: Color = LocalDfColours.current.muted) {
    Text(text, style = DfCapsStyle, color = color, modifier = modifier)
}

@Composable
fun DfCard(modifier: Modifier = Modifier, padding: PaddingValues = PaddingValues(16.dp), content: @Composable ColumnScope.() -> Unit) {
    val c = LocalDfColours.current
    Column(
        modifier = modifier.clip(DfCardShape).background(c.surface).border(1.dp, c.border, DfCardShape).padding(padding),
        content = content
    )
}

enum class ChipTone { SUCCESS, WARNING, NEUTRAL }

@Composable
fun StatusChip(text: String, tone: ChipTone, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    val (bg, fg) = when (tone) {
        ChipTone.SUCCESS -> c.successBg to c.successText
        ChipTone.WARNING -> c.warningBg to c.warningText
        ChipTone.NEUTRAL -> c.raised to c.muted
    }
    Text(
        text, color = fg, fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
        modifier = modifier.clip(RoundedCornerShape(50)).background(bg).padding(horizontal = 10.dp, vertical = 4.dp)
    )
}

private val ButtonHeight = 52.dp

@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val c = LocalDfColours.current
    Button(
        onClick = onClick, enabled = enabled, shape = DfCardShape,
        colors = ButtonDefaults.buttonColors(containerColor = c.primary, contentColor = c.onPrimary,
            disabledContainerColor = c.raised, disabledContentColor = c.muted),
        modifier = modifier.heightIn(min = ButtonHeight)
    ) { Text(text, fontSize = 16.sp, fontWeight = FontWeight.SemiBold) }
}

@Composable
fun SecondaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val c = LocalDfColours.current
    Button(
        onClick = onClick, enabled = enabled, shape = DfCardShape,
        colors = ButtonDefaults.buttonColors(containerColor = c.raised, contentColor = c.text,
            disabledContainerColor = c.raised, disabledContentColor = c.muted),
        modifier = modifier.heightIn(min = ButtonHeight)
    ) { Text(text, fontSize = 16.sp, fontWeight = FontWeight.SemiBold) }
}

@Composable
fun DangerButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    OutlinedButton(
        onClick = onClick, shape = DfCardShape, border = BorderStroke(1.dp, c.dangerText),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = c.dangerText),
        modifier = modifier.heightIn(min = ButtonHeight)
    ) { Text(text, fontSize = 16.sp, fontWeight = FontWeight.SemiBold) }
}

/** The 44 dp raised square buttons of the boards (search, pause, start, open). */
@Composable
fun RoundIconButton(icon: ImageVector, description: String, onClick: () -> Unit, modifier: Modifier = Modifier, size: Dp = 44.dp) {
    val c = LocalDfColours.current
    Surface(
        onClick = onClick, shape = DfCardShape, color = c.raised, contentColor = c.text,
        modifier = modifier.size(size).semantics { contentDescription = description }
    ) {
        Box(contentAlignment = Alignment.Center) { Icon(icon, contentDescription = null, modifier = Modifier.size(20.dp)) }
    }
}

/** A settings-style row: label, then a value or a control on the end. */
@Composable
fun SettingRow(label: String, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null, trailing: @Composable RowScope.() -> Unit = {}) {
    val c = LocalDfColours.current
    Row(
        modifier = modifier.fillMaxWidth().heightIn(min = 56.dp)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(label, color = c.text, fontSize = 15.sp, modifier = Modifier.weight(1f))
        trailing()
    }
}

@Composable
fun SettingValue(text: String) {
    Text(text, fontFamily = DfMono, fontSize = 12.sp, color = LocalDfColours.current.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/** A whole-row checkbox (one Tab stop, TalkBack reads the label and the state). */
@Composable
fun CheckRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Row(
        modifier = modifier.fillMaxWidth().heightIn(min = 56.dp)
            .toggleable(value = checked, role = Role.Checkbox, onValueChange = onChange)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(label, color = c.text, fontSize = 15.sp, modifier = Modifier.weight(1f))
        Checkbox(
            checked = checked, onCheckedChange = null,
            colors = CheckboxDefaults.colors(checkedColor = c.primary, uncheckedColor = c.muted, checkmarkColor = c.onPrimary)
        )
    }
}

@Composable
fun CardDivider() = HorizontalDivider(color = LocalDfColours.current.border, thickness = 1.dp)

/** Filter chip of board "MobDownloads": selected = primary, the others surface with a border. */
@Composable
fun FilterPill(text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Surface(
        onClick = onClick, shape = DfControlShape,
        color = if (selected) c.primary else c.surface,
        contentColor = if (selected) c.onPrimary else c.text,
        border = if (selected) null else BorderStroke(1.dp, c.border),
        modifier = modifier.heightIn(min = 44.dp).semantics {
            role = Role.Tab
            this.selected = selected
        }
    ) {
        Box(contentAlignment = Alignment.Center, modifier = Modifier.padding(horizontal = 16.dp)) {
            Text(text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/** The circle day chips of board "MobQueues". */
@Composable
fun DayChip(text: String, selected: Boolean, description: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Surface(
        onClick = onClick, shape = CircleShape,
        color = if (selected) c.primary else c.raised,
        contentColor = if (selected) c.onPrimary else c.text,
        modifier = modifier.size(44.dp).semantics {
            contentDescription = description
            role = Role.Checkbox
            toggleableState = ToggleableState(selected)
        }
    ) {
        Box(contentAlignment = Alignment.Center) { Text(text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold) }
    }
}
