package posttimetable.app

import android.graphics.BitmapFactory
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import posttimetable.core.Platform
import posttimetable.core.Target

object Icons {
    private fun icon(name: String, vararg paths: String) = ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
        for (p in paths) addPath(addPathNodes(p), stroke = SolidColor(Color.Black), strokeLineWidth = 1.9f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
    }.build()
    val calendar = icon("calendar", "M4,7a2,2 0 0,1 2,-2h12a2,2 0 0,1 2,2v11a2,2 0 0,1 -2,2h-12a2,2 0 0,1 -2,-2z", "M4,10h16", "M8,3v4", "M16,3v4")
    val list = icon("list", "M9,6h11", "M9,12h11", "M9,18h11", "M4,6h0.01", "M4,12h0.01", "M4,18h0.01")
    val person = icon("person", "M12,4a4,4 0 1,0 0.01,0z", "M4.5,20c0.8,-4 3.7,-6 7.5,-6s6.7,2 7.5,6")
    val sliders = icon("sliders", "M4,8h9", "M17,8h3", "M15,6a2,2 0 1,0 0.01,0z", "M4,16h3", "M11,16h9", "M9,14a2,2 0 1,0 0.01,0z")
    val plus = icon("plus", "M12,5v14", "M5,12h14")
    val close = icon("close", "M6,6l12,12", "M18,6l-12,12")
    val left = icon("left", "M14.5,6l-6,6 6,6")
    val right = icon("right", "M9.5,6l6,6 -6,6")
    val down = icon("down", "M7,10l5,5 5,-5")
}

@Composable
fun T(text: String, modifier: Modifier = Modifier, size: TextUnit = 16.sp, weight: FontWeight? = null, color: Color = LocalContentColor.current, lines: Int = Int.MAX_VALUE) =
    Text(text, modifier, fontSize = size, lineHeight = size * 1.35f, fontWeight = weight, color = color, maxLines = lines, overflow = TextOverflow.Ellipsis)
@Composable
fun Bold(text: String, modifier: Modifier = Modifier, size: TextUnit = 16.sp, color: Color = LocalContentColor.current, lines: Int = Int.MAX_VALUE) = T(text, modifier, size, FontWeight.SemiBold, color, lines)
@Composable
fun Small(text: String, modifier: Modifier = Modifier, color: Color = colors.ink2, lines: Int = Int.MAX_VALUE) = T(text, modifier, 14.5.sp, color = color, lines = lines)
@Composable
fun Title(text: String, modifier: Modifier = Modifier, size: TextUnit = 24.sp) = T(text, modifier.semantics { heading() }, size, FontWeight.Bold)

/** Text where *this* is bold and [this](https://…) is a link. */
@Composable
fun Rich(text: String, modifier: Modifier = Modifier, size: TextUnit = 16.sp, color: Color = LocalContentColor.current) {
    val uris = LocalUriHandler.current
    val s: AnnotatedString = remember(text) {
        buildAnnotatedString {
            var at = 0
            for (m in Regex("""\*([^*]+)\*|\[([^]]+)]\(([^)]+)\)""").findAll(text)) {
                append(text.substring(at, m.range.first))
                if (m.groupValues[1].isNotEmpty()) withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(m.groupValues[1]) }
                else withLink(LinkAnnotation.Url(m.groupValues[3], TextLinkStyles(SpanStyle(textDecoration = TextDecoration.Underline, fontWeight = FontWeight.Medium))) { try { uris.openUri(m.groupValues[3]) } catch (_: IllegalArgumentException) { } }) { append(m.groupValues[2]) }
                at = m.range.last + 1
            }
            append(text.substring(at))
        }
    }
    Text(s, modifier, fontSize = size, lineHeight = size * 1.35f, color = color)
}

enum class Kind { Plain, Go, New, Warn, Quiet }

@Composable
fun Btn(text: String, modifier: Modifier = Modifier, kind: Kind = Kind.Plain, enabled: Boolean = true, onClick: () -> Unit) {
    val k = colors
    val (back, ink) = when (kind) { Kind.Go -> k.go to k.goInk; Kind.New -> k.new to k.markInk; Kind.Warn -> k.paper to k.bad; Kind.Plain -> k.paper to k.ink; Kind.Quiet -> Color.Transparent to k.ink }
    Surface(onClick, modifier, enabled, RoundedCornerShape(12.dp), back.copy(alpha = if (enabled) back.alpha else back.alpha * .5f), ink.copy(alpha = if (enabled) 1f else .5f),
        border = when (kind) { Kind.Plain -> BorderStroke(1.5.dp, k.edge); Kind.Warn -> BorderStroke(1.5.dp, k.bad); else -> null }) {
        Box(Modifier.defaultMinSize(minHeight = 42.dp).padding(horizontal = 14.dp, vertical = 8.dp), Alignment.Center) { Text(text, fontSize = 16.sp, fontWeight = FontWeight.Medium) }
    }
}
@Composable
fun IconBtn(icon: ImageVector, name: String, modifier: Modifier = Modifier, onClick: () -> Unit) =
    Box(modifier.size(48.dp).clip(RoundedCornerShape(14.dp)).clickable(onClickLabel = name, role = Role.Button, onClick = onClick).semantics { contentDescription = name }, Alignment.Center) { Icon(icon, null, Modifier.size(24.dp)) }

@Composable
fun Card(modifier: Modifier = Modifier, color: Color = colors.paper, border: Color? = null, pad: PaddingValues = PaddingValues(14.dp, 12.dp), radius: Dp = 14.dp, content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(radius)).background(color).then(if (border != null) Modifier.border(1.5.dp, border, RoundedCornerShape(radius)) else Modifier).padding(pad), content = content)

@Composable
fun Wrap(modifier: Modifier = Modifier, gap: Dp = 8.dp, content: @Composable () -> Unit) = FlowRow(modifier, Arrangement.spacedBy(gap), Arrangement.spacedBy(gap)) { content() }
@Composable
fun Gap(h: Dp) = Spacer(Modifier.height(h))
@Composable
fun Line() = HorizontalDivider(color = colors.line)

/** A platform's two letters. Filled while it's still to come, an outline once it's done. */
@Composable
fun Code(p: Platform, t: Target? = null) {
    val k = colors
    val bad = t?.status == "failed" || t?.status == "missed"
    val done = t?.isPosted == true
    val color = if (bad) k.bad else if (done) k.good else k.of(p)
    val shape = RoundedCornerShape(6.dp)
    Box(Modifier.defaultMinSize(24.dp, 20.dp).clip(shape).then(if (bad || done) Modifier.border(1.5.dp, color, shape) else Modifier.background(color)).padding(horizontal = 5.dp).semantics { contentDescription = p.title }, Alignment.Center) {
        Text(p.code, fontSize = 11.5.sp, lineHeight = 14.sp, fontWeight = FontWeight.Bold, color = if (bad || done) color else Color.White)
    }
}
@Composable
fun Codes(targets: List<Pair<Platform, Target>>) = Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) { for ((p, t) in targets) Code(p, t) }

@Composable
fun Pick(on: Boolean, onPick: () -> Unit, modifier: Modifier = Modifier, label: @Composable () -> Unit) =
    Row(modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).selectable(on, role = Role.RadioButton, onClick = onPick).heightIn(min = 44.dp).padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        RadioButton(on, null); Spacer(Modifier.width(10.dp)); Box(Modifier.weight(1f)) { label() }
    }
@Composable
fun Tick(on: Boolean, label: String, modifier: Modifier = Modifier, enabled: Boolean = true, onChange: (Boolean) -> Unit) =
    Row(modifier.clip(RoundedCornerShape(10.dp)).toggleable(on, enabled = enabled, role = Role.Checkbox, onValueChange = onChange).heightIn(min = 44.dp).padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Checkbox(on, null, enabled = enabled); Spacer(Modifier.width(10.dp)); T(label)
    }

@Composable
fun <V> Choose(options: List<Pair<V, String>>, value: V, name: String, modifier: Modifier = Modifier, size: TextUnit = 16.sp, onPick: (V) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        Row(Modifier.clip(RoundedCornerShape(12.dp)).border(1.5.dp, colors.edge, RoundedCornerShape(12.dp)).background(colors.paper).clickable(onClickLabel = name, role = Role.DropdownList) { open = true }.heightIn(min = 42.dp).padding(start = 12.dp, end = 6.dp).semantics { contentDescription = name }, verticalAlignment = Alignment.CenterVertically) {
            T(options.find { it.first == value }?.second ?: "", Modifier.weight(1f, false).padding(vertical = 8.dp), size)
            Icon(Icons.down, null, Modifier.size(22.dp))
        }
        DropdownMenu(open, { open = false }, containerColor = colors.paper) {
            for ((v, label) in options) DropdownMenuItem({ T(label, weight = if (v == value) FontWeight.SemiBold else null) }, { open = false; if (v != value) onPick(v) })
        }
    }
}

@Composable
fun Field(value: String, name: String, modifier: Modifier = Modifier, secret: Boolean = false, lines: Int = 1, enabled: Boolean = true, keyboard: KeyboardOptions = KeyboardOptions.Default, onChange: (String) -> Unit) =
    OutlinedTextField(value, onChange, modifier.semantics { contentDescription = name }, enabled = enabled, singleLine = lines == 1, minLines = lines, maxLines = if (lines == 1) 1 else 12,
        textStyle = androidx.compose.ui.text.TextStyle(fontFamily = barlow, fontSize = 16.sp, lineHeight = 22.sp, color = colors.ink), shape = RoundedCornerShape(12.dp), keyboardOptions = keyboard,
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None, colors = OutlinedTextFieldDefaults.colors(unfocusedContainerColor = colors.paper, focusedContainerColor = colors.paper))

/** A small preview, loaded away from the main thread. */
@Composable
fun Picture(file: File, size: Dp, radius: Dp, name: String) {
    val picture by produceState<ImageBitmap?>(null, file) { value = withContext(Dispatchers.IO) { BitmapFactory.decodeFile(file.path)?.asImageBitmap() } }
    Box(Modifier.size(size).clip(RoundedCornerShape(radius)).background(colors.soft2)) { picture?.let { Image(it, name, Modifier.size(size), contentScale = ContentScale.Crop) } }
}
