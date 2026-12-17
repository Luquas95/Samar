package io.github.luquas95.samar.ui.vault

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.luquas95.samar.R

/**
 * Oprávnění ke sdílenému úložišti: na Androidu 11+ „Přístup ke všem souborům“
 * (`MANAGE_EXTERNAL_STORAGE`), na Androidu 8–10 runtime `READ/WRITE_EXTERNAL_STORAGE`.
 */
object StoragePermission {
    private val LEGACY = arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE)

    /** Na Androidu 11+ se oprávnění zapíná v systémovém nastavení, ne dialogem. */
    val usesSettingsScreen: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R

    fun isGranted(context: Context): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Environment.isExternalStorageManager()
        } else {
            LEGACY.all { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }
        }

    internal fun legacyPermissions(): Array<String> = LEGACY.copyOf()

    internal fun manageAllFilesIntent(context: Context): Intent =
        Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:${context.packageName}"))

    internal fun manageAllFilesFallbackIntent(): Intent = Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)

    internal fun appDetailsIntent(context: Context): Intent =
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))
}

/** Stav oprávnění pro Compose: [granted] se obnovuje při každém návratu do aplikace. */
@Stable
class StoragePermissionState internal constructor(
    granted: Boolean,
    private val onRequest: () -> Unit,
    private val onOpenSettings: () -> Unit,
) {
    var granted: Boolean by mutableStateOf(granted)
        internal set

    /** Zda už jednou žádost proběhla a nebyla udělena (pak nabídnout nastavení aplikace). */
    var deniedOnce: Boolean by mutableStateOf(false)
        internal set

    fun request() = onRequest()

    fun openAppSettings() = onOpenSettings()
}

@Composable
fun rememberStoragePermissionState(): StoragePermissionState {
    val context = LocalContext.current
    var deniedOnce by rememberSaveable { mutableStateOf(false) }
    val holder = remember { arrayOfNulls<StoragePermissionState>(1) }

    val settingsLauncher =
        rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
            holder[0]?.let { state ->
                state.granted = StoragePermission.isGranted(context)
                if (!state.granted) {
                    deniedOnce = true
                    state.deniedOnce = true
                }
            }
        }
    val legacyLauncher =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            holder[0]?.let { state ->
                state.granted = StoragePermission.isGranted(context)
                if (!state.granted) {
                    deniedOnce = true
                    state.deniedOnce = true
                }
            }
        }

    val state =
        remember {
            StoragePermissionState(
                granted = StoragePermission.isGranted(context),
                onRequest = {
                    if (StoragePermission.usesSettingsScreen) {
                        try {
                            settingsLauncher.launch(StoragePermission.manageAllFilesIntent(context))
                        } catch (error: ActivityNotFoundException) {
                            try {
                                settingsLauncher.launch(StoragePermission.manageAllFilesFallbackIntent())
                            } catch (fallback: ActivityNotFoundException) {
                                settingsLauncher.launch(StoragePermission.appDetailsIntent(context))
                            }
                        }
                    } else {
                        legacyLauncher.launch(StoragePermission.legacyPermissions())
                    }
                },
                onOpenSettings = {
                    try {
                        settingsLauncher.launch(StoragePermission.appDetailsIntent(context))
                    } catch (error: ActivityNotFoundException) {
                        // Bez obrazovky nastavení aplikace nezbývá než žádat znovu.
                    }
                },
            ).also { holder[0] = it }
        }
    state.deniedOnce = deniedOnce

    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        state.granted = StoragePermission.isGranted(context)
    }
    return state
}

/** Vysvětlující obrazovka bez oprávnění (aplikace bez něj nespadne, jen čeká). */
@Composable
fun PermissionRequiredContent(state: StoragePermissionState, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
    ) {
        Icon(
            imageVector = Icons.Filled.Lock,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier.size(48.dp),
        )
        Text(
            text = stringResource(R.string.vault_permission_title),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            text =
                stringResource(
                    if (StoragePermission.usesSettingsScreen) R.string.vault_permission_text else R.string.vault_permission_text_legacy,
                ),
            style = MaterialTheme.typography.bodyLarge,
            textAlign = TextAlign.Center,
            modifier = Modifier.widthIn(max = 560.dp),
        )
        Button(
            onClick = state::request,
            modifier = Modifier.widthIn(max = 400.dp).fillMaxWidth().heightIn(min = 48.dp),
        ) {
            Text(stringResource(R.string.vault_permission_grant))
        }
        if (state.deniedOnce) {
            Text(
                text = stringResource(R.string.vault_permission_denied),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.error,
                textAlign = TextAlign.Center,
                modifier = Modifier.widthIn(max = 560.dp),
            )
            OutlinedButton(
                onClick = state::openAppSettings,
                modifier = Modifier.widthIn(max = 400.dp).fillMaxWidth().heightIn(min = 48.dp),
            ) {
                Text(stringResource(R.string.vault_permission_app_settings))
            }
        }
    }
}
