package io.github.luquas95.samar.ui.settings

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.theme.SamarAlertDialog
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Verze aplikace z balíčku (`versionName`). */
internal fun appVersion(context: Context): String? =
    try {
        val info =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(context.packageName, 0)
            }
        info.versionName
    } catch (error: PackageManager.NameNotFoundException) {
        null
    }

/** Verze jádra nebo chyba (chybí knihovna, jiný kontrakt). */
private sealed interface CoreVersion {
    data object Loading : CoreVersion

    data class Known(val core: String, val contract: Int) : CoreVersion

    data class Failed(val error: UiError) : CoreVersion
}

/** Součást aplikace a její licence (popisky ve `strings_settings.xml`). */
private val COMPONENTS =
    listOf(
        R.string.settings_license_samar to R.string.settings_license_samar_text,
        R.string.settings_license_core to R.string.settings_license_core_text,
        R.string.settings_license_androidx to R.string.settings_license_apache,
        R.string.settings_license_kotlin to R.string.settings_license_apache,
        R.string.settings_license_font to R.string.settings_license_font_text,
        R.string.settings_license_icons to R.string.settings_license_icons_text,
        R.string.settings_license_phosphor to R.string.settings_license_phosphor_text,
        R.string.settings_license_art to R.string.settings_license_art_text,
    )

private const val FONT_LICENSE_ASSET = "licenses/LICENSE-Figtree.txt"
private const val ICONS_LICENSE_ASSET = "licenses/LICENSE-Lucide.txt"
private const val PHOSPHOR_LICENSE_ASSET = "licenses/LICENSE-Phosphor.txt"

/** Oddíl „O aplikaci“: verze aplikace a jádra, licence. */
@Composable
internal fun AboutSection(header: Boolean = true) {
    val context = LocalContext.current
    val version = remember(context) { appVersion(context) }
    val core by produceState<CoreVersion>(CoreVersion.Loading) {
        value =
            try {
                val info = CoreTools.version()
                CoreVersion.Known(info.core, info.contract)
            } catch (error: SamarException) {
                CoreVersion.Failed(UiError.of(error))
            }
    }
    var licenses by rememberSaveable { mutableStateOf(false) }
    var fontLicense by rememberSaveable { mutableStateOf(false) }
    var iconsLicense by rememberSaveable { mutableStateOf(false) }
    var phosphorLicense by rememberSaveable { mutableStateOf(false) }

    if (header) SectionHeader(stringResource(R.string.settings_section_about))
    InfoRow(
        title = stringResource(R.string.settings_about_version),
        value = version ?: stringResource(R.string.settings_about_unknown),
    )
    val coreText =
        when (val current = core) {
            CoreVersion.Loading -> stringResource(R.string.settings_loading)
            is CoreVersion.Known -> stringResource(R.string.settings_about_core_value, current.core, current.contract)
            is CoreVersion.Failed -> errorText(current.error)
        }
    InfoRow(
        title = stringResource(R.string.settings_about_core),
        value = coreText,
        valueColor = if (core is CoreVersion.Failed) MaterialTheme.colorScheme.error else null,
    )
    ClickRow(
        title = stringResource(R.string.settings_about_licenses),
        subtitle = stringResource(R.string.settings_about_licenses_desc),
        onClick = { licenses = true },
    )
    ClickRow(
        title = stringResource(R.string.settings_about_font_license),
        subtitle = stringResource(R.string.settings_license_font_text),
        onClick = { fontLicense = true },
    )
    ClickRow(
        title = stringResource(R.string.settings_about_icons_license),
        subtitle = stringResource(R.string.settings_license_icons_text),
        onClick = { iconsLicense = true },
    )
    ClickRow(
        title = stringResource(R.string.settings_about_phosphor_license),
        subtitle = stringResource(R.string.settings_license_phosphor_text),
        onClick = { phosphorLicense = true },
    )

    if (licenses) {
        SamarAlertDialog(
            onDismissRequest = { licenses = false },
            title = { Text(stringResource(R.string.settings_about_licenses)) },
            text = {
                Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    COMPONENTS.forEach { (name, license) ->
                        Column(modifier = Modifier.semantics(mergeDescendants = true) {}) {
                            Text(text = stringResource(name), style = MaterialTheme.typography.bodyLarge)
                            Text(
                                text = stringResource(license),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { licenses = false }) { Text(stringResource(R.string.action_close)) }
            },
        )
    }
    if (fontLicense) {
        LicenseDialog(R.string.settings_about_font_license, FONT_LICENSE_ASSET, onDismiss = { fontLicense = false })
    }
    if (iconsLicense) {
        LicenseDialog(R.string.settings_about_icons_license, ICONS_LICENSE_ASSET, onDismiss = { iconsLicense = false })
    }
    if (phosphorLicense) {
        LicenseDialog(R.string.settings_about_phosphor_license, PHOSPHOR_LICENSE_ASSET, onDismiss = { phosphorLicense = false })
    }
}

/** Plný text licence ([asset] z `assets/licenses`: písmo SIL OFL, ikony Lucide ISC, Phosphor MIT). */
@Composable
private fun LicenseDialog(title: Int, asset: String, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val maxHeight = (LocalConfiguration.current.screenHeightDp * 0.6f).dp
    val text by produceState<String?>(null, context, asset) {
        value =
            withContext(Dispatchers.IO) {
                try {
                    context.assets.open(asset).bufferedReader(Charsets.UTF_8).use { it.readText() }
                } catch (error: IOException) {
                    ""
                }
            }
    }
    SamarAlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                text = stringResource(title),
                modifier = Modifier.semantics { heading() },
            )
        },
        text = {
            val content = text
            when {
                content == null -> CircularProgressIndicator()
                content.isEmpty() ->
                    Text(
                        text = stringResource(R.string.settings_about_license_missing),
                        color = MaterialTheme.colorScheme.error,
                    )
                else ->
                    SelectionContainer {
                        Text(
                            text = content,
                            style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                            modifier =
                                Modifier
                                    .fillMaxWidth()
                                    .heightIn(max = maxHeight)
                                    .verticalScroll(rememberScrollState())
                                    .padding(end = 4.dp),
                        )
                    }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) }
        },
    )
}
