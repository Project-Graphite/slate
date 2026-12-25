package com.projectgraphite.slate

import android.app.Activity
import android.app.ActivityManager
import android.app.admin.DeviceAdminReceiver
import android.app.admin.DevicePolicyManager
import android.app.role.RoleManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.edit
import com.projectgraphite.slate.link.hex
import com.projectgraphite.slate.link.randomBytes
import com.projectgraphite.slate.link.sha256

class Keeper : DeviceAdminReceiver()

class Kiosk(private val context: Context) {
    private val policy = context.getSystemService(DevicePolicyManager::class.java)
    private val keeper = ComponentName(context, Keeper::class.java)
    private val home = ComponentName(context, "${context.packageName}.Home")
    private var asked = false
    var aside = false
    private val saved = context.getSharedPreferences("kiosk", Context.MODE_PRIVATE)

    val hasPin get() = saved.contains("pin")

    val complete get() = policy.isProfileOwnerApp(context.packageName) || policy.isDeviceOwnerApp(context.packageName)

    val mayDarken get() = policy.isAdminActive(keeper)

    fun asking(): Intent = Intent(DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN)
        .putExtra(DevicePolicyManager.EXTRA_DEVICE_ADMIN, keeper)
        .putExtra(DevicePolicyManager.EXTRA_ADD_EXPLANATION, "Slate uses this only to turn the screen off: when you press Screen off, when a mod asks and, if you choose it in the settings, when the PC does or when nobody touches the device.")

    fun darken() = mayDarken.also { if (it) policy.lockNow() }

    private val pinned get() = context.getSystemService(ActivityManager::class.java).lockTaskModeState != ActivityManager.LOCK_TASK_MODE_NONE

    fun apply(activity: Activity, on: Boolean) {
        val pinned = pinned
        if (on && (pinned || aside)) return
        context.packageManager.setComponentEnabledSetting(
            home,
            if (on) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DEFAULT,
            PackageManager.DONT_KILL_APP,
        )
        if (complete) {
            policy.clearPackagePersistentPreferredActivities(keeper, context.packageName)
            if (on) {
                policy.setLockTaskPackages(keeper, arrayOf(context.packageName))
                if (Build.VERSION.SDK_INT >= 28) policy.setLockTaskFeatures(keeper, DevicePolicyManager.LOCK_TASK_FEATURE_NONE)
                policy.addPersistentPreferredActivity(
                    keeper,
                    IntentFilter(Intent.ACTION_MAIN).apply {
                        addCategory(Intent.CATEGORY_HOME)
                        addCategory(Intent.CATEGORY_DEFAULT)
                    },
                    home,
                )
            }
        }
        if (!on) {
            asked = false
            if (pinned) activity.stopLockTask()
            return
        }
        val roles = if (Build.VERSION.SDK_INT >= 29 && !complete && !asked) context.getSystemService(RoleManager::class.java) else null
        asked = true
        if (roles?.isRoleHeld(RoleManager.ROLE_HOME) == false) activity.startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_HOME), 0)
        else activity.startLockTask()
    }

    fun stepAside(activity: Activity) {
        aside = true
        if (pinned) activity.stopLockTask()
    }

    fun setPin(pin: String, name: String = "pin") = saved.edit {
        if (pin.isEmpty()) remove(name) else hex(randomBytes(16)).let { salt -> putString(name, salt + seal(salt, pin)) }
    }

    fun unlocks(pin: String, name: String = "pin") = saved.getString(name, null)?.let { it.drop(32) == seal(it.take(32), pin) } == true

    fun guards(name: String) = saved.contains(name)

    private fun seal(salt: String, pin: String) = hex(sha256((salt + pin).toByteArray()))

    fun giveUp() = policy.clearProfileOwner(keeper)
}
