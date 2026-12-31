package app.charted

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import java.text.Normalizer

/** A readable language: Charted code, Tesseract model, English and own names. */
data class Language(val code: String, val model: String, val name: String, val own: String)

// In reading priority: Arabic script first, English last, as the recognizer expects.
val LANGUAGES = listOf(
    Language("ar", "ara", "Arabic", "العربية"),
    Language("fa", "fas", "Persian", "فارسی"),
    Language("ur", "urd", "Urdu", "اردو"),
    Language("bn", "ben", "Bengali", "বাংলা"),
    Language("zh", "chi_sim", "Chinese (Simplified)", "简体中文"),
    Language("zh-Hant", "chi_tra", "Chinese (Traditional)", "繁體中文"),
    Language("fr", "fra", "French", "Français"),
    Language("de", "deu", "German", "Deutsch"),
    Language("ht", "hat", "Haitian Creole", "Kreyòl ayisyen"),
    Language("hi", "hin", "Hindi", "हिन्दी"),
    Language("ja", "jpn", "Japanese", "日本語"),
    Language("ko", "kor", "Korean", "한국어"),
    Language("pt", "por", "Portuguese", "Português"),
    Language("qu", "que", "Quechua", "Runa Simi"),
    Language("ru", "rus", "Russian", "Русский"),
    Language("es", "spa", "Spanish", "Español"),
    Language("th", "tha", "Thai", "ไทย"),
    Language("tr", "tur", "Turkish", "Türkçe"),
    Language("vi", "vie", "Vietnamese", "Tiếng Việt"),
    Language("en", "eng", "English", "English"),
)

/** More languages at once makes reading slower and less accurate. */
private const val MAX_CHOSEN = 3

private val MARKS = Regex("\\p{M}+")

private fun fold(s: String) = Normalizer.normalize(s, Normalizer.Form.NFD).replace(MARKS, "").lowercase()

@Composable
fun LanguagePicker(chosen: List<String>, onDone: (List<String>) -> Unit, onDismiss: () -> Unit) {
    var query by remember { mutableStateOf("") }
    var selected by remember { mutableStateOf(chosen.toSet()) }
    val wanted = fold(query.trim())
    val shown = LANGUAGES
        .filter { fold(it.name).contains(wanted) || fold(it.own).contains(wanted) }
        .sortedBy { it.name }

    if (appCovered) return
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Languages on the page") },
        text = {
            Column {
                OutlinedTextField(query, { query = it }, label = { Text("Search") }, singleLine = true)
                Text("Choose up to $MAX_CHOSEN", Modifier.padding(vertical = 8.dp))
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(shown, key = { it.code }) { language ->
                        val on = language.code in selected
                        val enabled = on || selected.size < MAX_CHOSEN
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .toggleable(on, enabled = enabled, role = Role.Checkbox) {
                                    selected = if (it) selected + language.code else selected - language.code
                                }
                                .padding(vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Checkbox(checked = on, onCheckedChange = null, enabled = enabled)
                            Spacer(Modifier.width(12.dp))
                            Text(
                                if (language.name == language.own) language.name
                                else "${language.name} · ${language.own}"
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onDone(LANGUAGES.map { it.code }.filter { it in selected }) },
                enabled = selected.isNotEmpty()
            ) { Text("Done") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } }
    )
}
