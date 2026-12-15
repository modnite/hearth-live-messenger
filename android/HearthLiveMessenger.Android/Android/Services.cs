using Android.App;
using Android.Content;
using Android.Content.PM;
using Android.OS;
using Android.Runtime;

namespace HearthLiveMessenger.App.Droid
{
    /// <summary>
    /// Keeps the app's process, and with it Core's live connection to the Hearth
    /// server, running while you are signed in, the way the desktop client keeps
    /// running in the notification area. No Google push service is involved.
    /// </summary>
    [Service(Exported = false, ForegroundServiceType = ForegroundService.TypeSpecialUse)]
    [MetaData("android.app.PROPERTY_SPECIAL_USE_FGS_SUBTYPE",
        Value = "Keeps the user's chosen Hearth messenger server connection open so messages and calls arrive while signed in.")]
    internal sealed class ConnectionService : Service
    {
        public override IBinder OnBind(Intent intent) => null;

        public override StartCommandResult OnStartCommand(Intent intent, StartCommandFlags flags, int startId)
        {
            // Android restarts a sticky service in a fresh process after a crash, with no intent and
            // without the app having started: there is no session to keep alive, and building the
            // notification then failed (null context) and crashed a second time. Just stop.
            if (intent == null || AndroidPlatform.Context == null)
            {
                StopSelf();
                return StartCommandResult.NotSticky;
            }
            var notification = AndroidPlatform.SignedInNotification();
            if (Build.VERSION.SdkInt >= BuildVersionCodes.UpsideDownCake)
                StartForeground(AndroidPlatform.SignedInNotificationId, notification, ForegroundService.TypeSpecialUse);
            else
                StartForeground(AndroidPlatform.SignedInNotificationId, notification);
            return StartCommandResult.NotSticky;
        }
    }

    /// <summary>A call in progress: keeps the microphone (and camera) working with the screen off or another app open.</summary>
    [Service(Exported = false, ForegroundServiceType = ForegroundService.TypeMicrophone | ForegroundService.TypeCamera)]
    internal sealed class CallService : Service
    {
        public override IBinder OnBind(Intent intent) => null;

        public override StartCommandResult OnStartCommand(Intent intent, StartCommandFlags flags, int startId)
        {
            var notification = AndroidPlatform.OngoingCallNotification();
            if (Build.VERSION.SdkInt >= BuildVersionCodes.R)
            {
                var type = ForegroundService.TypeMicrophone;
                if (CheckSelfPermission(Android.Manifest.Permission.Camera) == Permission.Granted) type |= ForegroundService.TypeCamera;
                StartForeground(AndroidPlatform.OngoingCallNotificationId, notification, type);
            }
            else
            {
                StartForeground(AndroidPlatform.OngoingCallNotificationId, notification);
            }
            return StartCommandResult.NotSticky;
        }
    }
}
