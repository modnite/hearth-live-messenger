using System;
using System.Collections.Generic;
using System.Linq;
using Android.App;
using Android.Content;
using Android.Media;
using Android.OS;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App.Droid
{
    /// <summary>Fills Mobile.Platform with Android's notifications, sounds, services and call audio.</summary>
    internal static class AndroidPlatform
    {
        public const string MessagesChannel = "messages";
        public const string CallsChannel = "calls";
        public const string SignedInChannel = "signed-in";
        public const string OngoingCallChannel = "ongoing-call";

        public const int SignedInNotificationId = 1;
        public const int OngoingCallNotificationId = 2;
        private const int IncomingCallNotificationId = 3;

        private static Context _context;
        private static SoundPool _pool;
        private static readonly Dictionary<string, int> Sounds = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        private static readonly Dictionary<int, Action> Taps = new Dictionary<int, Action>();
        private static readonly HashSet<int> MessageIds = new HashSet<int>();
        private static int _nextTap = 100;

        private static string _ringingRoom;
        private static Action _answer;
        private static Action _decline;
        private static Ringtone _ringtone;

        public static void Install(Context context)
        {
            if (_context != null) return;
            _context = context.ApplicationContext ?? context;

            Platform.DataRoot = System.IO.Path.Combine(_context.FilesDir.AbsolutePath, "HearthLiveMessenger");
            Platform.DeviceName = Clean(Build.Manufacturer + "-" + Build.Model);
            Platform.SealSecret = KeystoreSeal.Seal;
            Platform.OpenSecret = KeystoreSeal.Open;
            Platform.OpenUrl = OpenUrl;
            Platform.PlaySound = PlaySound;
            Platform.Vibrate = Vibrate;
            Platform.NotifyMessage = NotifyMessage;
            Platform.ClearMessageNotifications = ClearMessages;
            Platform.SignedInChanged = SignedInChanged;
            Platform.NotifyIncomingCall = NotifyIncomingCall;
            Platform.CancelIncomingCall = CancelIncomingCall;
            Platform.CallActiveChanged = CallActiveChanged;
            Platform.SetSpeakerphone = SetSpeakerphone;
            Platform.RequestCallPermissions = camera =>
                MainActivity.Current == null ? System.Threading.Tasks.Task.FromResult(false) : MainActivity.Current.RequestCallPermissionsAsync(camera);
            Platform.CreateCallSurface = () => new WebViewCallSurface(MainActivity.Current ?? _context);
            Platform.CreateTextField = AndroidTextField.Create;

            CreateChannels();
            // Nothing here may touch Dispatcher.UIThread: this runs before Avalonia's Android
            // platform is set up, and the first touch fixes the UI thread's dispatcher for good.
            // Touched this early it becomes a do-nothing dispatcher: taps still work, but timers,
            // posted work and every frame after the first never run (the "frozen screen" bug).
        }

        private static bool _shellWired;

        /// <summary>Runs from MainActivity.OnCreate, once Avalonia and the pages exist.</summary>
        public static void WireShell()
        {
            if (_shellWired || PhoneShell.Current == null) return;
            _shellWired = true;
            PhoneShell.Current.SendToBackRequested += () => MainActivity.Current?.SendToBack();
        }

        internal static Context Context => _context;

        private static string Clean(string name)
        {
            var clean = new string((name ?? "phone").ToLowerInvariant()
                .Select(c => char.IsLetterOrDigit(c) || c == '-' || c == '_' || c == '.' ? c : '-').ToArray());
            if (clean.Length == 0) return "phone";
            return clean.Length > 32 ? clean.Substring(0, 32) : clean;
        }

        private static NotificationManager Manager => (NotificationManager)_context.GetSystemService(Context.NotificationService);

        private static void CreateChannels()
        {
            var manager = Manager;
            var messages = new NotificationChannel(MessagesChannel, "Messages", NotificationImportance.High)
            {
                Description = "New messages while Hearth Live Messenger is in the background.",
            };
            messages.SetSound(Android.Net.Uri.Parse("android.resource://" + _context.PackageName + "/raw/newalert"),
                new AudioAttributes.Builder().SetUsage(AudioUsageKind.NotificationCommunicationInstant).Build());
            messages.EnableVibration(true);
            manager.CreateNotificationChannel(messages);

            var calls = new NotificationChannel(CallsChannel, "Incoming calls", NotificationImportance.High)
            {
                Description = "Rings when someone calls you.",
            };
            calls.SetSound(RingtoneManager.GetDefaultUri(RingtoneType.Ringtone),
                new AudioAttributes.Builder().SetUsage(AudioUsageKind.NotificationRingtone).SetContentType(AudioContentType.Sonification).Build());
            calls.EnableVibration(true);
            calls.SetVibrationPattern(new long[] { 0, 800, 600, 800, 600 });
            manager.CreateNotificationChannel(calls);

            var signedIn = new NotificationChannel(SignedInChannel, "Signed in", NotificationImportance.Min)
            {
                Description = "Shown while you stay signed in, so messages keep arriving.",
            };
            signedIn.SetShowBadge(false);
            manager.CreateNotificationChannel(signedIn);

            var ongoing = new NotificationChannel(OngoingCallChannel, "Call in progress", NotificationImportance.Low);
            ongoing.SetShowBadge(false);
            manager.CreateNotificationChannel(ongoing);
        }

        // ------------------------------------------------------------------ links and sounds

        private static void OpenUrl(string url)
        {
            if (string.IsNullOrEmpty(url)) return;
            try
            {
                var intent = new Intent(Intent.ActionView, Android.Net.Uri.Parse(url));
                intent.AddFlags(ActivityFlags.NewTask);
                _context.StartActivity(intent);
            }
            catch (Exception ex)
            {
                Log.Write("open " + url + ": " + ex.Message);
            }
        }

        private static void PlaySound(string name)
        {
            if (_pool == null)
            {
                _pool = new SoundPool.Builder()
                    .SetMaxStreams(3)
                    .SetAudioAttributes(new AudioAttributes.Builder()
                        .SetUsage(AudioUsageKind.NotificationEvent)
                        .SetContentType(AudioContentType.Sonification).Build())
                    .Build();
                _pool.LoadComplete += (s, e) => { if (e.Status == 0) _pool.Play(e.SampleId, 1, 1, 1, 0, 1); };
            }

            int id;
            if (Sounds.TryGetValue(name, out id))
            {
                _pool.Play(id, 1, 1, 1, 0, 1);
                return;
            }
            try
            {
                using (var fd = _context.Assets.OpenFd("sounds/" + name + ".wav"))
                {
                    // Plays from LoadComplete the first time.
                    Sounds[name] = _pool.Load(fd, 1);
                }
            }
            catch (Exception ex)
            {
                Log.Write("sound " + name + ": " + ex.Message);
            }
        }

        private static void Vibrate()
        {
            try
            {
                Vibrator vibrator;
                if (Build.VERSION.SdkInt >= BuildVersionCodes.S)
                    vibrator = ((VibratorManager)_context.GetSystemService(Context.VibratorManagerService)).DefaultVibrator;
                else
                    vibrator = (Vibrator)_context.GetSystemService(Context.VibratorService);
                // The nudge's shake, felt: three quick knocks.
                vibrator?.Vibrate(VibrationEffect.CreateWaveform(new long[] { 0, 70, 60, 70, 60, 120 }, -1));
            }
            catch (Exception)
            {
            }
        }

        // ------------------------------------------------------------------ message notifications

        private static int RegisterTap(Action tap)
        {
            lock (Taps)
            {
                var id = _nextTap++;
                Taps[id] = tap;
                // Keep the newest few hundred; old notifications just open the app.
                if (Taps.Count > 300) Taps.Remove(Taps.Keys.Min());
                return id;
            }
        }

        internal static void RunTap(int id)
        {
            Action tap;
            lock (Taps)
            {
                if (!Taps.TryGetValue(id, out tap)) return;
                Taps.Remove(id);
            }
            tap?.Invoke();
        }

        private static PendingIntent ActivityIntent(int requestCode, Action<Intent> extras)
        {
            var intent = new Intent(_context, typeof(MainActivity));
            intent.SetFlags(ActivityFlags.NewTask | ActivityFlags.SingleTop);
            extras?.Invoke(intent);
            return PendingIntent.GetActivity(_context, requestCode, intent, PendingIntentFlags.UpdateCurrent | PendingIntentFlags.Immutable);
        }

        private static void NotifyMessage(string title, string text, string key, Action tap)
        {
            try
            {
                var id = 1000 + (int)((uint)(key ?? title ?? string.Empty).GetHashCode() % 100000);
                var tapId = RegisterTap(tap);
                var builder = new Notification.Builder(_context, MessagesChannel)
                    .SetSmallIcon(Resource.Drawable.ic_stat_hearth)
                    .SetColor(Android.Graphics.Color.ParseColor("#3C7FB1"))
                    .SetContentTitle(title)
                    .SetContentText(text)
                    .SetStyle(new Notification.BigTextStyle().BigText(text))
                    .SetCategory(Notification.CategoryMessage)
                    .SetAutoCancel(true)
                    .SetContentIntent(ActivityIntent(tapId, i => i.PutExtra(MainActivity.ExtraToast, tapId)));
                Manager.Notify(id, builder.Build());
                lock (MessageIds) MessageIds.Add(id);
            }
            catch (Exception ex)
            {
                Log.Write("notify: " + ex.Message);
            }
        }

        private static void ClearMessages()
        {
            int[] ids;
            lock (MessageIds)
            {
                ids = MessageIds.ToArray();
                MessageIds.Clear();
            }
            foreach (var id in ids) Manager.Cancel(id);
        }

        // ------------------------------------------------------------------ signed in

        private static void SignedInChanged(bool signedIn)
        {
            // Ask for notifications once there is something to notify about, not over the sign-in page.
            if (signedIn) MainActivity.Current?.AskForNotifications();
            try
            {
                var intent = new Intent(_context, typeof(ConnectionService));
                if (signedIn) _context.StartForegroundService(intent);
                else _context.StopService(intent);
            }
            catch (Exception ex)
            {
                // Android 12+ refuses to start a foreground service from the background;
                // the next time the app is opened it starts.
                Log.Write("connection service: " + ex.Message);
            }
        }

        internal static Notification SignedInNotification()
        {
            var name = Phone.Account?.Me == null ? null
                : (string.IsNullOrWhiteSpace(Phone.Account.Me.DisplayName) ? Phone.Account.Me.Username : Phone.Account.Me.DisplayName);
            return new Notification.Builder(_context, SignedInChannel)
                .SetSmallIcon(Resource.Drawable.ic_stat_hearth)
                .SetColor(Android.Graphics.Color.ParseColor("#3C7FB1"))
                .SetContentTitle("Hearth Live Messenger")
                .SetContentText(name == null ? "Signed in" : "Signed in as " + MainWindow.Displayable(name))
                .SetOngoing(true)
                .SetShowWhen(false)
                .SetContentIntent(ActivityIntent(1, null))
                .Build();
        }

        // ------------------------------------------------------------------ calls

        private static void NotifyIncomingCall(string roomId, string caller, string title, Action answer, Action decline)
        {
            _ringingRoom = roomId;
            _answer = answer;
            _decline = decline;

            if (PhoneShell.Current != null && PhoneShell.Current.AppInFront)
            {
                // The call page is already on screen: just ring.
                StartRingtone();
                return;
            }

            try
            {
                var open = ActivityIntent(2, i => i.PutExtra(MainActivity.ExtraRoom, roomId));
                var accept = ActivityIntent(3, i =>
                {
                    i.PutExtra(MainActivity.ExtraRoom, roomId);
                    i.PutExtra(MainActivity.ExtraAnswer, true);
                });
                var refuse = PendingIntent.GetBroadcast(_context, 4,
                    new Intent(_context, typeof(DeclineReceiver)).PutExtra(MainActivity.ExtraRoom, roomId),
                    PendingIntentFlags.UpdateCurrent | PendingIntentFlags.Immutable);

                var builder = new Notification.Builder(_context, CallsChannel)
                    .SetSmallIcon(Resource.Drawable.ic_stat_hearth)
                    .SetColor(Android.Graphics.Color.ParseColor("#3C7FB1"))
                    .SetContentTitle(caller)
                    .SetContentText("Hearth Live Messenger call" + (title != caller ? " in " + title : string.Empty))
                    .SetCategory(Notification.CategoryCall)
                    .SetOngoing(true)
                    .SetAutoCancel(false)
                    .SetTimeoutAfter(60000)
                    .SetContentIntent(open)
                    .SetFullScreenIntent(open, true);

                if (Build.VERSION.SdkInt >= BuildVersionCodes.S)
                {
                    var person = new Person.Builder().SetName(caller).SetImportant(true).Build();
                    builder.SetStyle(Notification.CallStyle.ForIncomingCall(person, refuse, accept));
                }
                else
                {
                    builder.AddAction(new Notification.Action.Builder((Android.Graphics.Drawables.Icon)null, "Decline", refuse).Build());
                    builder.AddAction(new Notification.Action.Builder((Android.Graphics.Drawables.Icon)null, "Answer", accept).Build());
                }
                Manager.Notify(IncomingCallNotificationId, builder.Build());
            }
            catch (Exception ex)
            {
                Log.Write("call notification: " + ex.Message);
                StartRingtone();
            }
        }

        private static void StartRingtone()
        {
            try
            {
                StopRingtone();
                _ringtone = RingtoneManager.GetRingtone(_context, RingtoneManager.GetDefaultUri(RingtoneType.Ringtone));
                if (_ringtone == null) return;
                if (Build.VERSION.SdkInt >= BuildVersionCodes.P) _ringtone.Looping = true;
                _ringtone.Play();
            }
            catch (Exception)
            {
            }
        }

        private static void StopRingtone()
        {
            try { _ringtone?.Stop(); } catch (Exception) { }
            _ringtone = null;
        }

        private static void CancelIncomingCall(string roomId)
        {
            if (roomId != null && _ringingRoom != null && roomId != _ringingRoom) return;
            StopRingtone();
            _ringingRoom = null;
            _answer = null;
            _decline = null;
            try { Manager.Cancel(IncomingCallNotificationId); } catch (Exception) { }
        }

        /// <summary>Answer on the call notification.</summary>
        internal static void RunAnswer(string roomId)
        {
            var answer = roomId == _ringingRoom ? _answer : null;
            StopRingtone();
            try { Manager.Cancel(IncomingCallNotificationId); } catch (Exception) { }
            answer?.Invoke();
        }

        /// <summary>The call notification itself was tapped: show the ringing call page.</summary>
        internal static void RunCallTap(string roomId)
        {
            var page = PhoneShell.Current?.Pages.OfType<CallWindow>().FirstOrDefault(c => c.Room != null && c.Room.Id == roomId);
            if (page != null) page.Activate();
            else Phone.OpenRoom(roomId);
            if (roomId == _ringingRoom) StartRingtone();
        }

        internal static void RunDecline(string roomId)
        {
            var decline = roomId == _ringingRoom ? _decline : null;
            CancelIncomingCall(roomId);
            decline?.Invoke();
        }

        private static string _callTitle;

        private static void CallActiveChanged(string title, bool active)
        {
            var audio = (AudioManager)_context.GetSystemService(Context.AudioService);
            if (active)
            {
                _callTitle = title;
                StopRingtone();
                try { audio.Mode = Mode.InCommunication; } catch (Exception) { }
                try { _context.StartForegroundService(new Intent(_context, typeof(CallService))); }
                catch (Exception ex) { Log.Write("call service: " + ex.Message); }
            }
            else
            {
                try
                {
                    if (Build.VERSION.SdkInt >= BuildVersionCodes.S) audio.ClearCommunicationDevice();
                    else audio.SpeakerphoneOn = false;
                    audio.Mode = Mode.Normal;
                }
                catch (Exception) { }
                try { _context.StopService(new Intent(_context, typeof(CallService))); } catch (Exception) { }
            }
        }

        internal static Notification OngoingCallNotification()
        {
            var builder = new Notification.Builder(_context, OngoingCallChannel)
                .SetSmallIcon(Resource.Drawable.ic_stat_hearth)
                .SetColor(Android.Graphics.Color.ParseColor("#3C7FB1"))
                .SetContentTitle(_callTitle ?? "Call")
                .SetContentText("Call in progress. Tap to return.")
                .SetCategory(Notification.CategoryCall)
                .SetOngoing(true)
                .SetUsesChronometer(true)
                .SetContentIntent(ActivityIntent(5, null));
            return builder.Build();
        }

        private static void SetSpeakerphone(bool on)
        {
            try
            {
                var audio = (AudioManager)_context.GetSystemService(Context.AudioService);
                if (Build.VERSION.SdkInt >= BuildVersionCodes.S)
                {
                    var devices = audio.AvailableCommunicationDevices;
                    // Speaker on: the loudspeaker. Off: a headset if one is connected, else the earpiece.
                    AudioDeviceInfo pick = null;
                    if (on) pick = devices.FirstOrDefault(d => d.Type == AudioDeviceType.BuiltinSpeaker);
                    else
                    {
                        pick = devices.FirstOrDefault(d => d.Type == AudioDeviceType.BluetoothSco || d.Type == AudioDeviceType.BleHeadset
                                                           || d.Type == AudioDeviceType.WiredHeadset || d.Type == AudioDeviceType.UsbHeadset)
                               ?? devices.FirstOrDefault(d => d.Type == AudioDeviceType.BuiltinEarpiece);
                    }
                    if (pick != null) audio.SetCommunicationDevice(pick);
                }
                else
                {
                    audio.SpeakerphoneOn = on;
                }
            }
            catch (Exception ex)
            {
                Log.Write("speaker: " + ex.Message);
            }
        }
    }

    [BroadcastReceiver(Exported = false)]
    internal sealed class DeclineReceiver : BroadcastReceiver
    {
        public override void OnReceive(Context context, Intent intent)
        {
            var room = intent?.GetStringExtra(MainActivity.ExtraRoom);
            Dispatcher.UIThread.Post(() => AndroidPlatform.RunDecline(room));
        }
    }
}
